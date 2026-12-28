use crate::{desktop::Desktop, storage::ManagedApp};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, ImageReader};

use sha2::{Digest, Sha256};
use std::{fs, io::Cursor, path::Path};

// PrivateExtractIconsW silently enlarges small frames. Read the first icon
// group's GRPICONDIRENTRY sizes before asking it to render index zero.
#[cfg(any(windows, test))]
fn frame_sizes(group: &[u8]) -> Option<Vec<i32>> {
    if group.get(..4)? != [0, 0, 1, 0] {
        return None;
    }
    let count = u16::from_le_bytes(group.get(4..6)?.try_into().ok()?) as usize;
    let mut sizes: Vec<_> = group
        .get(6..6 + count * 14)?
        .as_chunks::<14>()
        .0
        .iter()
        .filter(|entry| entry[0] == entry[1])
        .map(|entry| {
            if entry[0] == 0 {
                256
            } else {
                i32::from(entry[0])
            }
        })
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    (!sizes.is_empty()).then_some(sizes)
}

#[cfg(windows)]
fn native_sizes(path: &[u16]) -> Option<Vec<i32>> {
    use windows_sys::Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::*,
        UI::WindowsAndMessaging::RT_GROUP_ICON,
    };

    unsafe extern "system" fn first_group(
        module: HMODULE,
        kind: *const u16,
        name: *const u16,
        output: isize,
    ) -> i32 {
        // The enumeration is synchronous. Copy dimensions before unmapping the file.
        unsafe {
            let resource = FindResourceW(module, name, kind);
            if !resource.is_null() {
                let len = SizeofResource(module, resource) as usize;
                let bytes = LockResource(LoadResource(module, resource)).cast::<u8>();
                if !bytes.is_null() && len <= 1_000_000 {
                    *(output as *mut Option<Vec<i32>>) =
                        frame_sizes(std::slice::from_raw_parts(bytes, len));
                }
            }
        }
        0
    }
    let mut sizes: Option<Vec<i32>> = None;
    unsafe {
        // Resource-only mapping: never run the target binary or load its imports.
        let module = LoadLibraryExW(
            path.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        );
        if !module.is_null() {
            EnumResourceNamesW(
                module,
                RT_GROUP_ICON,
                Some(first_group),
                std::ptr::addr_of_mut!(sizes) as isize,
            );
            FreeLibrary(module);
        }
    }
    sizes
}

#[cfg(windows)]
fn extract(path: &Path) -> Option<DynamicImage> {
    use std::os::windows::ffi::OsStrExt;
    if !path.is_file() {
        return None;
    }
    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let sizes = native_sizes(&path).unwrap_or_else(|| vec![32, 16]);
    sizes
        .into_iter()
        .take(6)
        .find_map(|size| render(&path, size).filter(usable))
}

#[cfg(windows)]
fn render(path: &[u16], size: i32) -> Option<DynamicImage> {
    use std::ptr::null_mut;
    use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    let len = (size * size * 4) as usize;
    // Ask Windows for the closest high-DPI frame and render to a top-down BGRA DIB.
    unsafe {
        let mut icon = null_mut();
        if PrivateExtractIconsW(path.as_ptr(), 0, size, size, &mut icon, null_mut(), 1, 0) != 1
            || icon.is_null()
        {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = None;
        if !dc.is_null() && !bitmap.is_null() && !bits.is_null() {
            bits.cast::<u8>().write_bytes(0, len);
            let old = SelectObject(dc, bitmap);
            if !old.is_null()
                && DrawIconEx(dc, 0, 0, icon, size, size, 0, null_mut(), DI_NORMAL) != 0
            {
                GdiFlush();
                let mut pixels = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
                for p in pixels.as_chunks_mut::<4>().0 {
                    p.swap(0, 2);
                    let alpha = p[3] as u32;
                    if let Some(alpha) = std::num::NonZeroU32::new(alpha) {
                        for channel in &mut p[..3] {
                            *channel = (*channel as u32 * 255 / alpha).min(255) as u8;
                        }
                    }
                }
                result = image::RgbaImage::from_raw(size as u32, size as u32, pixels)
                    .map(DynamicImage::ImageRgba8);
            }
            SelectObject(dc, old);
        }
        DeleteObject(bitmap);
        DeleteDC(dc);
        DestroyIcon(icon);
        result
    }
}
#[cfg(not(windows))]
fn extract(_: &Path) -> Option<DynamicImage> {
    None
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok().filter(usable)
}

fn usable(img: &DynamicImage) -> bool {
    use image::GenericImageView;
    let mut visible = 0;
    let mut varied = false;
    let first = img.get_pixel(0, 0);
    for (_, _, p) in img.pixels() {
        if p[3] >= 16 {
            visible += 1;
        }
        varied |= p != first;
        if varied && visible >= 4 {
            return true;
        }
    }
    false
}

fn resolution(img: &DynamicImage) -> u32 {
    img.width().min(img.height())
}

fn local(app: &ManagedApp) -> Option<DynamicImage> {
    let native = extract(&app.executable);
    if native.as_ref().is_some_and(|img| resolution(img) >= 64) {
        return native;
    }
    native
        .into_iter()
        .chain(
            fs::read_dir(&app.install_path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ico")))
                .take(4)
                .filter_map(|p| {
                    if p.metadata().ok()?.len() > 2_000_000 {
                        return None;
                    }
                    decode(&fs::read(p).ok()?)
                }),
        )
        .max_by_key(resolution)
}
pub(crate) fn installed_icon(path: &Path) -> Option<String> {
    let mut png = Cursor::new(Vec::new());
    fit(extract(path)?)
        .write_to(&mut png, ImageFormat::Png)
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(png.into_inner())
    ))
}

fn fit(img: DynamicImage) -> DynamicImage {
    if img.width().max(img.height()) > 192 {
        img.resize(192, 192, image::imageops::FilterType::Lanczos3)
    } else {
        img
    }
}

// Only use bytes already on disk. A GitHub URL alone is not permission to
// request an avatar when opening the list. Never reuse v2's forced 128px renders.
fn cached_avatar(root: &Path, app: &ManagedApp) -> Option<DynamicImage> {
    if !app.verified || app.npm_package.is_some() {
        return None;
    }
    let owner = app.repository.split_once('/').map(|(owner, _)| owner)?;
    // Also look for a repository-only thumbnail (a subscription has no
    // executable). Do not borrow another executable's cached local icon.
    [
        format!("https://github.com/{owner}.png"),
        format!("|{}", app.repository),
    ]
    .into_iter()
    .find_map(|source| {
        let key = Sha256::digest(source);
        cached(&root.join(format!("{key:x}.png")))
            .map(|(_, img)| img)
            .filter(|img| resolution(img) >= 64)
    })
}

fn cached(path: &Path) -> Option<(Vec<u8>, DynamicImage)> {
    if path.metadata().ok()?.len() > 200_000 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let img = decode(&bytes)?;
    Some((bytes, img))
}

pub async fn get(d: &Desktop, app: &ManagedApp) -> Option<String> {
    let root = d.paths.database.parent()?.parent()?.join("icons");
    // Leave old cache files untouched.
    let key = Sha256::digest(format!(
        "v3|{}|{}",
        app.executable.display(),
        app.repository
    ));
    let path = root.join(format!("{key:x}.png"));
    let img = if let Some((bytes, img)) = cached(&path) {
        if resolution(&img) <= 32
            && let Some(avatar) = cached_avatar(&root, app)
        {
            avatar
        } else {
            return Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
        }
    } else {
        let source = local(app);
        if source.as_ref().is_none_or(|img| resolution(img) <= 32) {
            cached_avatar(&root, app).or(source)?
        } else {
            source?
        }
    };
    let mut out = Cursor::new(Vec::new());
    fit(img).write_to(&mut out, ImageFormat::Png).ok()?;
    let data = out.into_inner();
    if fs::create_dir_all(root).is_ok() {
        let _ = fs::write(path, &data);
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(data)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        InstallMode,
        storage::{AppPaths, MemorySecrets},
    };
    #[test]
    fn native_frames_are_sorted_without_inventing_resolution() {
        let mut group = vec![0, 0, 1, 0, 5, 0];
        for size in [16, 32, 32, 128, 0] {
            group.extend([size, size]);
            group.extend([0; 12]);
        }
        assert_eq!(frame_sizes(&group), Some(vec![256, 128, 32, 16]));
        assert_eq!(frame_sizes(&group[..12]), None);
        group[4] = 2;
        assert_eq!(frame_sizes(&group), Some(vec![32, 16]));
    }

    #[test]
    fn blank_frames_are_rejected() {
        let mut image = image::RgbaImage::new(64, 64);
        image.put_pixel(1, 1, image::Rgba([255, 55, 20, 0]));
        assert!(!usable(&image.into()));
        let white = image::RgbaImage::from_pixel(64, 64, image::Rgba([255; 4]));
        assert!(!usable(&white.into()));
        assert!(decode(b"not an image").is_none());
    }

    #[test]
    fn cached_subscription_fallback_requires_a_verified_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = ManagedApp::new(
            "Test".into(),
            tmp.path().join("app.exe"),
            InstallMode::Portable,
            "org/app".into(),
        )
        .unwrap();
        let key = Sha256::digest("|org/app");
        let file = tmp.path().join(format!("{key:x}.png"));
        fs::write(&file, include_bytes!("../../../src-tauri/icons/32x32.png")).unwrap();
        assert!(cached_avatar(tmp.path(), &app).is_none());
        fs::write(
            &file,
            include_bytes!("../../../src-tauri/icons/128x128.png"),
        )
        .unwrap();
        assert_eq!(cached_avatar(tmp.path(), &app).unwrap().width(), 128);
        app.verified = false;
        assert!(cached_avatar(tmp.path(), &app).is_none());
    }

    #[tokio::test]
    async fn cached_github_icon_can_replace_a_small_thumbnail_but_not_a_good_one() {
        let tmp = tempfile::tempdir().unwrap();
        let d = Desktop::new(
            AppPaths::new(tmp.path()),
            std::sync::Arc::new(MemorySecrets::default()),
        )
        .unwrap();
        let app = ManagedApp::new(
            "Test".into(),
            tmp.path().join("test.exe"),
            InstallMode::Portable,
            "test/demo".into(),
        )
        .unwrap();
        let root = tmp.path().join("icons");
        fs::create_dir_all(&root).unwrap();
        let cache = Sha256::digest(format!(
            "v3|{}|{}",
            app.executable.display(),
            app.repository
        ));
        let path = root.join(format!("{cache:x}.png"));
        let key = Sha256::digest("https://github.com/test.png");
        let avatar = root.join(format!("{key:x}.png"));
        let small = include_bytes!("../../../src-tauri/icons/32x32.png");
        fs::write(&path, small).unwrap();
        fs::write(&avatar, b"invalid").unwrap();
        let fallback = get(&d, &app).await.unwrap();
        assert!(fallback.ends_with(&STANDARD.encode(small)));
        fs::write(
            &avatar,
            include_bytes!("../../../src-tauri/icons/128x128.png"),
        )
        .unwrap();
        let sharp = get(&d, &app).await.unwrap();
        assert_ne!(sharp, fallback);
        assert_eq!(cached(&path).unwrap().1.width(), 128);
        fs::write(
            &avatar,
            include_bytes!("../../../src-tauri/icons/128x128@2x.png"),
        )
        .unwrap();
        assert_eq!(get(&d, &app).await.unwrap(), sharp);
    }
    #[test]
    fn never_enlarge_small_sources() {
        for size in [16, 32, 128, 192, 512] {
            assert_eq!(
                fit(DynamicImage::new_rgba8(size, size)).width(),
                size.min(192)
            );
        }
    }
    #[tokio::test]
    async fn isolated_icon_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let d = Desktop::new(
            AppPaths::new(tmp.path()),
            std::sync::Arc::new(MemorySecrets::default()),
        )
        .unwrap();
        let ico = tmp.path().join("test.ico");
        fs::write(&ico, include_bytes!("../../../src-tauri/icons/icon.ico")).unwrap();
        #[cfg(windows)]
        assert!(extract(&ico).is_some());
        let app = ManagedApp::new(
            "Test".into(),
            tmp.path().join("test.exe"),
            InstallMode::Portable,
            "test/demo".into(),
        )
        .unwrap();
        let legacy = Sha256::digest(format!("{}|{}", app.executable.display(), app.repository));
        let root = tmp.path().join("icons");
        fs::create_dir_all(&root).unwrap();
        DynamicImage::new_rgba8(128, 128)
            .save(root.join(format!("{legacy:x}.png")))
            .unwrap();
        let first = get(&d, &app).await.unwrap();
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
        assert!(first.starts_with("data:image/png;base64,iVBOR"));
        fs::remove_file(ico).unwrap();
        assert_eq!(get(&d, &app).await.unwrap(), first);
    }
}
