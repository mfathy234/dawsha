//! Windows taskbar badge and terminal progress state with a replaceable sink.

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

/// The platform's taskbar sink.
#[derive(Default)]
pub struct SystemTaskbar;

/// Updates the process-wide taskbar controller, skipping values already shown.
pub fn sync_system_taskbar(state: TaskbarState) -> Result<bool, String> {
    static CONTROLLER: std::sync::OnceLock<std::sync::Mutex<TaskbarController<SystemTaskbar>>> =
        std::sync::OnceLock::new();
    let controller =
        CONTROLLER.get_or_init(|| std::sync::Mutex::new(TaskbarController::new(SystemTaskbar)));
    let mut controller = controller
        .lock()
        .map_err(|_| "Taskbar state could not be updated.".to_string())?;
    controller.update(state)
}

impl TaskbarSink for SystemTaskbar {
    fn apply(&mut self, state: TaskbarState) -> Result<(), String> {
        #[cfg(windows)]
        return windows_apply(state);
        #[cfg(not(windows))]
        {
            let _ = state;
            Ok(())
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn windows_apply(state: TaskbarState) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

    let title: Vec<u16> = "Dawsha Native (preview)"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: The title buffer is NUL-terminated and remains alive while FindWindowW reads it.
    let hwnd = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) }
        .map_err(|_| "Windows could not find the Dawsha taskbar button.".to_string())?;
    // SAFETY: This worker initializes COM on its own thread and balances successful initialization below.
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if initialized.is_err() {
        return Err("Windows could not prepare taskbar updates.".to_string());
    }
    let result = update_taskbar(hwnd, state);
    // SAFETY: CoInitializeEx succeeded on this thread.
    unsafe { CoUninitialize() };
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
    // SAFETY: hwnd is a live window returned by FindWindowW.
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

    let (and_mask, xor_mask, description) = badge_icon(waiting);
    // SAFETY: Each icon mask contains 32 bytes for a 16 by 16 monochrome image.
    let icon = if waiting == 0 {
        HICON::default()
    } else {
        unsafe { CreateIcon(None, 16, 16, 1, 1, and_mask.as_ptr(), xor_mask.as_ptr()) }
            .map_err(|_| "Windows could not draw the taskbar badge.".to_string())?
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

#[cfg(windows)]
fn badge_icon(waiting: usize) -> ([u8; 32], [u8; 32], String) {
    let label = if waiting > 9 {
        "9+".to_string()
    } else {
        waiting.to_string()
    };
    let patterns: &[&[&str]] = if label == "9+" {
        &[
            &["111", "101", "111", "001", "111"],
            &["000", "010", "111", "010", "000"],
        ]
    } else {
        let digits = [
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
        let digit = waiting.min(9);
        let selected = digits.get(digit).map_or(&digits[0], |pattern| pattern);
        return draw_badge(&[selected], label);
    };
    draw_badge(patterns, label)
}

#[cfg(windows)]
fn draw_badge(patterns: &[&[&str]], label: String) -> ([u8; 32], [u8; 32], String) {
    let mut and_mask = [0xff; 32];
    let mut xor_mask = [0; 32];
    let scale = 2;
    let width = patterns.len() * (3 * scale + scale) - scale;
    let left = (16usize.saturating_sub(width)) / 2;
    let top = 3usize;
    for (digit_index, rows) in patterns.iter().enumerate() {
        for (row_index, row) in rows.iter().enumerate() {
            for (column_index, pixel) in row.bytes().enumerate() {
                if pixel != b'1' {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = left + digit_index * 4 * scale + column_index * scale + dx;
                        let y = top + row_index * scale + dy;
                        if x >= 16 || y >= 16 {
                            continue;
                        }
                        let byte = y * 2 + x / 8;
                        let bit = 0x80 >> (x % 8);
                        if let Some(mask) = and_mask.get_mut(byte) {
                            *mask &= !bit;
                        }
                        if let Some(mask) = xor_mask.get_mut(byte) {
                            *mask |= bit;
                        }
                    }
                }
            }
        }
    }
    (and_mask, xor_mask, format!("{label} sessions waiting"))
}
