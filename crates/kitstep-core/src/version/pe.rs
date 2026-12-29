use std::{os::windows::ffi::OsStrExt, path::Path, ptr};
use windows::{
    Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    },
    core::PCWSTR,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Copy the value before the backing version block goes out of scope.
fn query<'a>(data: &'a [u8], name: &str, text: bool) -> Option<&'a [u8]> {
    let mut p = ptr::null_mut();
    let mut len = 0;
    let key = wide(name);
    // SAFETY: data was initialized by GetFileVersionInfoW and the name is NUL terminated.
    unsafe { VerQueryValueW(data.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut p, &mut len) }
        .ok()
        .ok()?;
    let start = (p as usize).checked_sub(data.as_ptr() as usize)?;
    let size = (len as usize).checked_mul(if text { 2 } else { 1 })?;
    data.get(start..start.checked_add(size)?)
}
pub(crate) fn read(path: &Path) -> Option<String> {
    metadata(path)?.version
}

pub(crate) fn metadata(path: &Path) -> Option<super::ProductInfo> {
    let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let file = PCWSTR(wide_path.as_ptr());
    // SAFETY: wide_path is alive for both calls, and the buffer has the requested size.
    let size = unsafe { GetFileVersionInfoSizeW(file, None) };
    if size == 0 || size > 16 * 1024 * 1024 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(file, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let mut info = super::ProductInfo::default();
    let translations = query(&data, r"\VarFileInfo\Translation", false).unwrap_or_default();
    for t in translations.as_chunks::<4>().0.iter().take(32).chain(&[
        [9, 4, 176, 4],
        [9, 4, 228, 4],
        [4, 8, 176, 4],
    ]) {
        let lang = u16::from_le_bytes([t[0], t[1]]);
        let page = u16::from_le_bytes([t[2], t[3]]);
        info.fill(|name| {
            let key = format!(r"\StringFileInfo\{lang:04x}{page:04x}\{name}");
            let bytes = query(&data, &key, true)?;
            let words: Vec<_> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .take_while(|c| *c != 0)
                .take(256)
                .collect();
            Some(String::from_utf16_lossy(&words))
        });
        if info.version.is_some()
            && info.product_name.is_some()
            && info.file_description.is_some()
            && info.company_name.is_some()
        {
            break;
        }
    }
    info.version = info.version.or_else(|| fixed_version(&data));
    Some(info)
}

fn fixed_version(data: &[u8]) -> Option<String> {
    let bytes = query(data, r"\", false)?;
    if bytes.len() < size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    // SAFETY: checked size above, VS_FIXEDFILEINFO contains only integer fields.
    let info = unsafe { bytes.as_ptr().cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    if info.dwSignature != 0xfeef04bd {
        return None;
    }
    let (a, b) = if info.dwFileVersionMS | info.dwFileVersionLS == 0 {
        (info.dwProductVersionMS, info.dwProductVersionLS)
    } else {
        (info.dwFileVersionMS, info.dwFileVersionLS)
    };
    if a | b == 0 {
        return None;
    }
    Some(format!(
        "{}.{}.{}.{}",
        a >> 16,
        a & 65535,
        b >> 16,
        b & 65535
    ))
}
