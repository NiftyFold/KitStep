use super::*;
use std::os::windows::{
    ffi::OsStringExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{GUID, HSTRING},
};
use windows_sys::Win32::Storage::FileSystem::*;

// Query the Property table read-only. Opening an MSI database never starts
// an installation or executes custom actions.
pub(super) fn msi_version(path: &Path) -> Option<String> {
    use windows_sys::Win32::System::ApplicationInstallationAndServicing::*;
    struct Handle(MSIHANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    MsiCloseHandle(self.0);
                }
            }
        }
    }
    let (mut db, mut view, mut row) = (Handle(0), Handle(0), Handle(0));
    let name = HSTRING::from(path.as_os_str());
    let query =
        windows_sys::core::w!("SELECT `Value` FROM `Property` WHERE `Property`='ProductVersion'");
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // Handles and both NUL-terminated strings outlive all calls. The buffer
    // length is in UTF-16 code units. Reject truncation and missing rows.
    unsafe {
        if MsiOpenDatabaseW(name.as_ptr(), std::ptr::null(), &mut db.0) != 0
            || MsiDatabaseOpenViewW(db.0, query, &mut view.0) != 0
            || MsiViewExecute(view.0, 0) != 0
            || MsiViewFetch(view.0, &mut row.0) != 0
            || MsiRecordGetStringW(row.0, 1, buf.as_mut_ptr(), &mut len) != 0
        {
            return None;
        }
    }
    String::from_utf16(&buf[..len as usize]).ok()
}

fn known(id: &GUID) -> Result<PathBuf> {
    // The shell allocates a null-terminated string, including for redirected folders.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None)?;
        let path = std::ffi::OsString::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(path.into())
    }
}

pub(super) fn folders() -> Result<Folders> {
    let local = known(&FOLDERID_LocalAppData)?;
    let roaming = known(&FOLDERID_RoamingAppData)?;
    let protected = [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Pictures,
        FOLDERID_Videos,
        FOLDERID_Music,
        FOLDERID_Windows,
    ]
    .iter()
    .map(known)
    .chain([Ok(roaming.join("orca"))])
    .collect::<Result<_>>()?;
    Ok(Folders {
        local,
        roaming,
        temp: std::env::temp_dir(),
        common: known(&FOLDERID_ProgramData)?,
        downloads: known(&FOLDERID_Downloads)?,
        protected,
    })
}

// Read raw targets only. Never call Resolve, invoke a shortcut, or follow a
// junction into another directory. Run ShellLink on its own STA.
pub(super) fn shortcuts() -> Result<Vec<(String, PathBuf)>> {
    std::thread::spawn(|| {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        let result = (|| {
            let mut links = Vec::new();
            for id in [FOLDERID_Programs, FOLDERID_CommonPrograms] {
                let root = known(&id)?;
                if !root.to_string_lossy().starts_with(r"\\") && root.try_exists()? {
                    read_links(&root, &mut links, 0)?;
                }
            }
            Ok(links)
        })();
        unsafe { CoUninitialize() };
        result
    })
    .join()
    .map_err(|_| anyhow::anyhow!("无法读取开始菜单"))?
}

fn read_links(dir: &Path, result: &mut Vec<(String, PathBuf)>, depth: usize) -> Result<()> {
    use windows::core::Interface;
    if depth > 8 || linked(&fs::symlink_metadata(dir)?) {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let m = entry.metadata()?;
        if linked(&m) {
            continue;
        }
        if m.is_dir() {
            read_links(&path, result, depth + 1)?;
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            let mut target = [0u16; 32768];
            // Both the input path and the output buffer live through the calls.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let file: IPersistFile = link.cast()?;
                if file
                    .Load(&HSTRING::from(path.as_os_str()), STGM_READ)
                    .is_err()
                    || link
                        .GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                        .is_err()
                {
                    continue;
                }
            }
            if let Some(end) = target.iter().position(|&c| c == 0).filter(|&end| end > 0) {
                result.push((
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    std::ffi::OsString::from_wide(&target[..end]).into(),
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn linked(m: &fs::Metadata) -> bool {
    linked_attributes(m.file_attributes())
}

pub(super) fn linked_attributes(attributes: u32) -> bool {
    attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(super) fn identity(path: &Path, dir: bool) -> Result<u64> {
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(if dir {
            FILE_SHARE_READ | FILE_SHARE_WRITE
        } else {
            0
        })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .map_err(|_| anyhow::anyhow!(BUSY))?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The handle is live and opened without following the final link.
    ensure!(
        unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0,
        BUSY
    );
    ensure!(
        !linked_attributes(info.dwFileAttributes) && (dir || info.nNumberOfLinks == 1),
        LINK
    );
    Ok(((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64)
}

pub(super) fn processes() -> Result<Vec<PathBuf>> {
    Ok(crate::updater::windows::process_images()?
        .into_iter()
        .map(|(_, path)| norm(&path))
        .collect())
}

// Run Shell operations in their own STA, independent of the WebView and Tokio.
pub(super) fn recycle(path: &Path) -> Result<()> {
    let name = HSTRING::from(path.as_os_str());
    std::thread::spawn(move || -> windows::core::Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = (|| {
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
                op.SetOperationFlags(
                    FOFX_RECYCLEONDELETE
                        | FOF_ALLOWUNDO
                        | FOF_NOCONFIRMATION
                        | FOF_NOERRORUI
                        | FOF_SILENT
                        | FOFX_EARLYFAILURE,
                )?;
                let item: IShellItem = SHCreateItemFromParsingName(&name, None)?;
                op.DeleteItem(&item, None)?;
                op.PerformOperations()?;
                if op.GetAnyOperationsAborted()?.as_bool() {
                    return Err(windows::core::Error::empty());
                }
                Ok(())
            })();
            CoUninitialize();
            result
        }
    })
    .join()
    .map_err(|_| anyhow::anyhow!("回收站不可用"))??;
    ensure!(!path.try_exists()?, "文件仍在原处");
    Ok(())
}

#[cfg(test)]
#[test]
fn menu_index_reads_local_shortcut_target_without_resolving_or_launching() {
    use windows::core::Interface;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Menu/Tools");
    fs::create_dir_all(&dir).unwrap();
    let target = tmp.path().join("client.exe");
    fs::write(&target, []).unwrap();
    let shortcut = dir.join("粉笔学生端.lnk");
    let mut links = Vec::new();
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(target.as_os_str())).unwrap();
            let file: IPersistFile = link.cast().unwrap();
            file.Save(&HSTRING::from(shortcut.as_os_str()), true)
                .unwrap();
        }
        read_links(&tmp.path().join("Menu"), &mut links, 0).unwrap();
        CoUninitialize();
    }
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].0, "粉笔学生端");
    // Windows runners can hand out 8.3 short tempdir paths while ShellLink returns long paths.
    assert_eq!(
        norm(&fs::canonicalize(&links[0].1).unwrap()),
        norm(&fs::canonicalize(&target).unwrap())
    );
}
