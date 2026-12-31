//! Taskbar badge and terminal progress state (on macOS the badge of the Dock icon) with a replaceable sink.

/// One terminal's current progress indication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskbarProgress {
    /// OSC progress state: normal, error, indeterminate or paused.
    pub state: u8,
    /// Completion percentage from zero to one hundred.
    pub percent: u8,
}

/// The state shown on the main taskbar button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TaskbarState {
    /// Number of sessions waiting for the user.
    pub waiting: usize,
    /// Progress selected from the live terminal sessions.
    pub progress: Option<TaskbarProgress>,
}

/// A taskbar implementation, replaceable by a fake in tests.
pub trait TaskbarSink {
    /// Applies a changed badge and progress state.
    fn apply(&mut self, state: TaskbarState) -> Result<(), String>;
}

/// Applies taskbar state only when the value changes.
pub struct TaskbarController<S> {
    sink: S,
    last: Option<TaskbarState>,
}

impl<S: TaskbarSink> TaskbarController<S> {
    /// Creates a controller with no value applied yet.
    pub fn new(sink: S) -> Self {
        Self { sink, last: None }
    }

    /// Applies `state` only when it differs from the last successful application.
    pub fn update(&mut self, state: TaskbarState) -> Result<bool, String> {
        if self.last == Some(state) {
            return Ok(false);
        }
        self.sink.apply(state)?;
        self.last = Some(state);
        Ok(true)
    }

    /// Returns the sink for test inspection.
    pub fn sink(&self) -> &S {
        &self.sink
    }
}

/// The platform's taskbar sink, for the button of one window. The Dock has one icon for the whole app and shows the badge
/// only.
pub struct SystemTaskbar {
    /// The window's handle. Not used on macOS.
    pub hwnd: isize,
}

impl TaskbarSink for SystemTaskbar {
    fn apply(&mut self, state: TaskbarState) -> Result<(), String> {
        #[cfg(windows)]
        return windows_apply(self.hwnd, state);
        #[cfg(target_os = "macos")]
        {
            use objc2_foundation::{MainThreadMarker, NSString};
            let main = MainThreadMarker::new()
                .ok_or_else(|| "The Dock can only be updated from the main thread.".to_string())?;
            let label = badge_label(state.waiting).map(|label| NSString::from_str(&label));
            objc2_app_kit::NSApplication::sharedApplication(main)
                .dockTile()
                .setBadgeLabel(label.as_deref());
            Ok(())
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = state;
            Ok(())
        }
    }
}

/// What the Dock badge says; nothing while nobody waits.
#[cfg(target_os = "macos")]
fn badge_label(waiting: usize) -> Option<String> {
    (waiting > 0).then(|| waiting.to_string())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn windows_apply(hwnd: isize, state: TaskbarState) -> Result<(), String> {
    use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    // The value is only compared by Windows, which refuses a handle that is no window.
    let hwnd = HWND(std::ptr::with_exposed_provenance_mut(hwnd.cast_unsigned()));
    // SAFETY: This worker initializes COM on its own thread and balances successful initialization below.
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // A pooled thread that already uses the other COM model can still reach the taskbar.
    if initialized.is_err() && initialized != RPC_E_CHANGED_MODE {
        return Err("Windows could not prepare taskbar updates.".to_string());
    }
    let result = update_taskbar(hwnd, state);
    if initialized.is_ok() {
        // SAFETY: CoInitializeEx succeeded on this thread.
        unsafe { CoUninitialize() };
    }
    result
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn update_taskbar(
    hwnd: windows::Win32::Foundation::HWND,
    state: TaskbarState,
) -> Result<(), String> {
    use windows::core::GUID;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::ITaskbarList3;

    let class = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
    // SAFETY: The system taskbar COM class is requested in-process with its documented interface.
    let taskbar: ITaskbarList3 = unsafe { CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER) }
        .map_err(|_| "Windows could not connect to the taskbar.".to_string())?;
    // SAFETY: This is the taskbar interface returned by COM.
    unsafe { taskbar.HrInit() }
        .map_err(|_| "Windows could not initialize taskbar updates.".to_string())?;
    apply_progress(&taskbar, hwnd, state.progress)?;
    apply_badge(&taskbar, hwnd, state.waiting)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn apply_progress(
    taskbar: &windows::Win32::UI::Shell::ITaskbarList3,
    hwnd: windows::Win32::Foundation::HWND,
    progress: Option<TaskbarProgress>,
) -> Result<(), String> {
    use windows::Win32::UI::Shell::{
        TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED,
    };
    let (flag, percent) = match progress {
        None => (TBPF_NOPROGRESS, 0),
        Some(progress) => {
            let flag = match progress.state {
                1 => TBPF_NORMAL,
                2 => TBPF_ERROR,
                3 => TBPF_INDETERMINATE,
                4 => TBPF_PAUSED,
                _ => TBPF_NOPROGRESS,
            };
            (flag, progress.percent)
        }
    };
    // SAFETY: The call takes the handle by value and fails on one that is no window.
    unsafe { taskbar.SetProgressState(hwnd, flag) }
        .map_err(|_| "Windows could not update taskbar progress.".to_string())?;
    if progress.is_some_and(|progress| progress.state != 3) {
        // SAFETY: The taskbar accepts a 0..=100 value against the fixed total 100.
        unsafe { taskbar.SetProgressValue(hwnd, u64::from(percent), 100) }
            .map_err(|_| "Windows could not update taskbar progress.".to_string())?;
    }
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn apply_badge(
    taskbar: &windows::Win32::UI::Shell::ITaskbarList3,
    hwnd: windows::Win32::Foundation::HWND,
    waiting: usize,
) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{CreateIcon, DestroyIcon, HICON};

    let pixels = overlay_bitmap(waiting);
    let mask = transparency_mask(&pixels);
    let icon = if waiting == 0 {
        HICON::default()
    } else {
        // SAFETY: The mask holds 32 rows of 32 bits and the pixels 32 by 32 values of 32 bits.
        unsafe { CreateIcon(None, 32, 32, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
            .map_err(|_| "Windows could not draw the taskbar badge.".to_string())?
    };
    let description = match waiting {
        0 => String::new(),
        count => format!("{count} waiting for you"),
    };
    let wide: Vec<u16> = description.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The icon and description remain valid for the duration of the call.
    let overlay = unsafe { taskbar.SetOverlayIcon(hwnd, icon, PCWSTR(wide.as_ptr())) };
    if !icon.is_invalid() {
        // SAFETY: CreateIcon returned this owned handle, which is no longer needed after SetOverlayIcon.
        let destroyed = unsafe { DestroyIcon(icon) };
        if destroyed.is_err() {
            return Err("Windows could not release the taskbar badge.".to_string());
        }
    }
    overlay.map_err(|_| "Windows could not update the taskbar badge.".to_string())
}

const SIZE: usize = 32;
const AMBER: [u8; 4] = [0x24, 0xa5, 0xf5, 255];
const INK: [u8; 4] = [0x04, 0x12, 0x1a, 255];
const PLUS: [&str; 5] = ["000", "010", "111", "010", "000"];
const DIGITS: [[&str; 5]; 10] = [
    ["111", "101", "101", "101", "111"],
    ["010", "110", "010", "010", "111"],
    ["111", "001", "111", "100", "111"],
    ["111", "001", "111", "001", "111"],
    ["101", "101", "111", "001", "001"],
    ["111", "100", "111", "001", "111"],
    ["111", "100", "111", "101", "111"],
    ["111", "001", "010", "010", "010"],
    ["111", "101", "111", "101", "111"],
    ["111", "101", "111", "001", "111"],
];

/// The released badge: a 32 by 32 BGRA picture of an amber disc with the count, or "9+" above nine.
pub fn overlay_bitmap(count: usize) -> Vec<u8> {
    let mut pixels = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            // Distances from the centre, doubled so they stay whole numbers.
            let (dx, dy) = ((2 * x + 1).abs_diff(SIZE), (2 * y + 1).abs_diff(SIZE));
            if dx * dx + dy * dy <= (SIZE - 1) * (SIZE - 1) {
                put(&mut pixels, x, y, AMBER);
            }
        }
    }
    let glyphs: &[[&str; 5]] = match DIGITS.get(count) {
        Some(digit) => std::slice::from_ref(digit),
        None => &[DIGITS[9], PLUS],
    };
    let scale = if glyphs.len() > 1 { 3 } else { 4 };
    let width = glyphs.len() * 4 * scale - scale;
    let (left, top) = ((SIZE - width).div_ceil(2), (SIZE - 5 * scale).div_ceil(2));
    for (index, rows) in glyphs.iter().enumerate() {
        for (row, cells) in rows.iter().enumerate() {
            for (column, _) in cells.bytes().enumerate().filter(|(_, cell)| *cell == b'1') {
                let x = left + (index * 4 + column) * scale;
                let y = top + row * scale;
                for offset in 0..scale * scale {
                    put(&mut pixels, x + offset % scale, y + offset / scale, INK);
                }
            }
        }
    }
    pixels
}

fn put(pixels: &mut [u8], x: usize, y: usize, colour: [u8; 4]) {
    let at = (y * SIZE + x) * 4;
    if let Some(pixel) = pixels.get_mut(at..at + 4) {
        pixel.copy_from_slice(&colour);
    }
}

/// The one-bit mask beside the colour picture: a set bit is a pixel that lets the taskbar through.
#[cfg(windows)]
fn transparency_mask(pixels: &[u8]) -> [u8; SIZE * SIZE / 8] {
    let mut mask = [0u8; SIZE * SIZE / 8];
    for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        if pixel.get(3) == Some(&0) {
            if let Some(byte) = mask.get_mut(index / 8) {
                *byte |= 0x80 >> (index % 8);
            }
        }
    }
    mask
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn the_dock_badge_is_empty_while_nobody_waits() {
        assert_eq!(super::badge_label(0), None);
        assert_eq!(super::badge_label(12).as_deref(), Some("12"));
    }
}
