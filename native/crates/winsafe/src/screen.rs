//! Keeps a window without a title bar reachable: one whose top strip is on no screen is brought back.

/// The least of the window's top strip that must be on a screen to take hold of it, in pixels.
#[cfg(windows)]
const GRAB_WIDTH: i32 = 80;
#[cfg(windows)]
const GRAB_HEIGHT: i32 = 24;

/// Moves the window into the nearest screen's work area when its top strip cannot be reached there.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn keep_on_screen(window: u64) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };

    let handle = HWND(window as usize as *mut core::ffi::c_void);
    let mut rect = RECT::default();
    // SAFETY: the handle comes from the running window; a stale one makes the calls fail, which is ignored.
    // Both structures are owned here and sized as the calls require.
    unsafe {
        if GetWindowRect(handle, &mut rect).is_err() {
            return;
        }
        let strip = RECT {
            bottom: rect.top + GRAB_HEIGHT,
            ..rect
        };
        let monitor = MonitorFromRect(&strip, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let work = info.rcWork;
        let Some((x, y)) = placed(
            (rect.left, rect.top, rect.right, rect.bottom),
            (work.left, work.top, work.right, work.bottom),
        ) else {
            return;
        };
        let _ = SetWindowPos(
            handle,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(not(windows))]
pub fn keep_on_screen(_window: u64) {}

/// Where a window (left, top, right, bottom) goes in a work area, or nothing when it can stay.
#[cfg(windows)]
fn placed(window: (i32, i32, i32, i32), work: (i32, i32, i32, i32)) -> Option<(i32, i32)> {
    let (left, top, right, bottom) = window;
    let seen = right.min(work.2) - left.max(work.0);
    if seen >= GRAB_WIDTH && top >= work.1 && top + GRAB_HEIGHT <= work.3 {
        return None;
    }
    let x = left.min(work.2 - (right - left)).max(work.0);
    let y = top.min(work.3 - (bottom - top)).max(work.1);
    Some((x, y))
}
