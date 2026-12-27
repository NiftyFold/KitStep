use std::sync::Mutex;
use tauri::{
    LogicalSize, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent,
    utils::config::WindowConfig,
};
use windows_sys::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::LoadIconWithScaleDown, WindowsAndMessaging::*},
};

// Work area, non-client frame and desktop coordinates are physical pixels.
// Keep the minimum logical so Windows can rescale it when switching displays.
fn fit_axis(work: u32, frame: u32, scale: f64, preferred: f64, minimum: f64) -> (u32, f64, i32) {
    let available = work.saturating_sub(frame);
    let margin = (12.0 * scale).round() as u32;
    let room = available.saturating_sub(2 * margin).max(1);
    let size = room.min((preferred * scale).round() as u32);
    let offset = available.saturating_sub(size) / 2;
    (size, minimum.min(size as f64 / scale), offset as i32)
}

pub fn place(window: &WebviewWindow, config: &WindowConfig) -> tauri::Result<()> {
    let Some(monitor) = window.current_monitor()? else {
        return Ok(());
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
    let outer = window.outer_size()?;
    let inner = window.inner_size()?;
    let (width, min_width, left) = fit_axis(
        work.size.width,
        outer.width.saturating_sub(inner.width),
        scale,
        config.width,
        config.min_width.unwrap_or_default(),
    );
    let (height, min_height, top) = fit_axis(
        work.size.height,
        outer.height.saturating_sub(inner.height),
        scale,
        config.height,
        config.min_height.unwrap_or_default(),
    );
    window.set_min_size(Some(LogicalSize::new(min_width, min_height)))?;
    window.set_size(PhysicalSize::new(width, height))?;
    window.set_position(PhysicalPosition::new(
        work.position.x + left,
        work.position.y + top,
    ))
}

// Tauri embeds the multi-frame ICO as group 32512. Prefer scaling down a larger
// frame for fractional DPI. Only destroy handles we own, never Tao's originals.
#[derive(Default)]
struct WindowIcons([isize; 2]);

impl WindowIcons {
    fn update(&mut self, hwnd: isize, scale: f64) {
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            if module.is_null() {
                return;
            }
            for (slot, (kind, logical)) in
                self.0.iter_mut().zip([(ICON_SMALL, 16.), (ICON_BIG, 32.)])
            {
                let size = (logical * scale).round() as i32;
                let mut icon = std::ptr::null_mut();
                if LoadIconWithScaleDown(module, IDI_APPLICATION, size, size, &mut icon) >= 0
                    && !icon.is_null()
                {
                    SendMessageW(hwnd as _, WM_SETICON, kind as usize, icon as isize);
                    if *slot != 0 {
                        DestroyIcon(*slot as _);
                    }
                    *slot = icon as isize;
                }
            }
        }
    }
}

impl Drop for WindowIcons {
    fn drop(&mut self) {
        for icon in self.0 {
            if icon != 0 {
                unsafe {
                    DestroyIcon(icon as _);
                }
            }
        }
    }
}

pub fn install_icons(window: &WebviewWindow) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0 as isize;
    let mut icons = WindowIcons::default();
    icons.update(hwnd, window.scale_factor()?);
    let icons = Mutex::new(icons);
    window.on_window_event(move |event| {
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = event
            && let Ok(mut icons) = icons.lock()
        {
            icons.update(hwnd, *scale_factor);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_area_matrix_includes_title_bar_and_taskbar() {
        for (width, height, scale, full_size) in [
            (1920, 1080, 1., true),
            (1920, 1080, 1.25, true),
            (1920, 1080, 1.5, false),
            (2560, 1440, 1.25, true),
            (2560, 1440, 1.5, true),
            (3840, 2160, 1.5, true),
            (3840, 2160, 2., true),
            (1366, 768, 1., false),
            (1280, 800, 1., false),
            (1024, 768, 1.25, false),
        ] {
            let mut unchanged = true;
            for (work, frame, preferred, min) in [
                (width, 16., 1180., 960.),
                (height - (40. * scale) as u32, 40., 760., 640.),
            ] {
                let frame = (frame * scale) as u32;
                let (size, minimum, offset) = fit_axis(work, frame, scale, preferred, min);
                assert!(minimum <= min && (minimum * scale).round() as u32 <= size);
                assert!(offset >= (12. * scale) as i32);
                assert!(work.abs_diff(size + frame + 2 * offset as u32) <= 1);
                unchanged &= size == (preferred * scale) as u32;
            }
            assert_eq!(unchanged, full_size);
        }
    }

    #[test]
    fn tiny_work_area_clamps_minimum_without_underflow() {
        assert_eq!(fit_axis(800, 80, 2., 760., 640.), (672, 336., 24));
        assert_eq!(fit_axis(32, 80, 2., 760., 640.), (1, 0.5, 0));
    }
}
