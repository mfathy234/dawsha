//! Safe hotkey and foreground-window capture calls for Snap.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(windows)]
struct ScreenDc(windows::Win32::Graphics::Gdi::HDC);

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: the device context came from GetDC and is released once.
        let _ = unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(None, self.0) };
    }
}

#[cfg(windows)]
struct MemoryDc(windows::Win32::Graphics::Gdi::HDC);

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: the memory context was made here and is deleted once.
        let _ = unsafe { windows::Win32::Graphics::Gdi::DeleteDC(self.0) };
    }
}

#[cfg(windows)]
struct Dib(windows::Win32::Graphics::Gdi::HBITMAP);

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: the bitmap was made here and is no longer selected.
        let _ = unsafe { windows::Win32::Graphics::Gdi::DeleteObject(self.0.into()) };
    }
}

#[cfg(windows)]
struct Selection {
    dc: windows::Win32::Graphics::Gdi::HDC,
    previous: windows::Win32::Graphics::Gdi::HGDIOBJ,
}

#[cfg(windows)]
struct ProcessHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: OpenProcess gave this handle, and it is closed once.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for Selection {
    fn drop(&mut self) {
        // SAFETY: the context is still alive, and gets back what it held before.
        let _ = unsafe { windows::Win32::Graphics::Gdi::SelectObject(self.dc, self.previous) };
    }
}

/// Cuts a contained rectangle from a top-down BGRA buffer.
pub fn crop_pixels(
    pixels: &[u8],
    source_width: u32,
    source_height: u32,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let source_width = usize::try_from(source_width).ok()?;
    let source_height = usize::try_from(source_height).ok()?;
    let left = usize::try_from(left).ok()?;
    let top = usize::try_from(top).ok()?;
    let width = usize::try_from(width).ok()?;
    let height = usize::try_from(height).ok()?;
    let stride = source_width.checked_mul(4)?;
    if pixels.len() != stride.checked_mul(source_height)?
        || width == 0
        || height == 0
        || left.checked_add(width)? > source_width
        || top.checked_add(height)? > source_height
    {
        return None;
    }
    let mut cropped = Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?);
    for row in top..top + height {
        let start = row.checked_mul(stride)?.checked_add(left.checked_mul(4)?)?;
        cropped.extend_from_slice(&pixels[start..start + width * 4]);
    }
    Some(cropped)
}

#[cfg(windows)]
pub struct Hotkey {
    thread_id: u32,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl Hotkey {
    /// Registers a system hotkey on a message thread and sends one item per press.
    pub fn register(
        modifiers: u32,
        key: u32,
    ) -> Result<(Self, std::sync::mpsc::Receiver<()>), String> {
        use std::sync::mpsc;
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (press_tx, press_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || hotkey_thread(modifiers, key, ready_tx, press_tx));
        let thread_id = ready_rx
            .recv()
            .map_err(|_| "Windows could not start the shortcut.".to_owned())??;
        Ok((
            Self {
                thread_id,
                thread: Some(thread),
            },
            press_rx,
        ))
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for Hotkey {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        // SAFETY: the id belongs to the live message thread created in register.
        let _ = unsafe {
            PostThreadMessageW(
                self.thread_id,
                WM_QUIT,
                Default::default(),
                Default::default(),
            )
        };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn hotkey_thread(
    modifiers: u32,
    key: u32,
    ready: std::sync::mpsc::SyncSender<Result<u32, String>>,
    presses: std::sync::mpsc::Sender<()>,
) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, MSG, PM_NOREMOVE, WM_HOTKEY,
    };
    // SAFETY: this call returns the id used only to post WM_QUIT to this thread.
    let thread_id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    // SAFETY: null HWND makes registration thread-owned; no pointer is passed.
    let registered =
        unsafe { RegisterHotKey(None, 1, HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT, key) };
    if registered.is_err() {
        let _ = ready.send(Err("That shortcut is already in use.".into()));
        return;
    }
    let mut queued = MSG::default();
    // SAFETY: this creates the thread message queue before the owner can post WM_QUIT.
    let _ = unsafe { PeekMessageW(&mut queued, None, 0, 0, PM_NOREMOVE) };
    if ready.send(Ok(thread_id)).is_err() {
        // SAFETY: this thread owns hotkey id 1.
        let _ = unsafe { UnregisterHotKey(None, 1) };
        return;
    }
    let mut message = MSG::default();
    loop {
        // SAFETY: Windows writes a MSG into this live local structure.
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }
        if message.message == WM_HOTKEY && message.wParam.0 == 1 {
            let _ = presses.send(());
        }
    }
    // SAFETY: this thread owns hotkey id 1 and releases it before exiting.
    let _ = unsafe { UnregisterHotKey(None, 1) };
}

#[cfg(not(windows))]
pub struct Hotkey;

#[cfg(not(windows))]
impl Hotkey {
    pub fn register(_: u32, _: u32) -> Result<(Self, std::sync::mpsc::Receiver<()>), String> {
        Err("Window shortcuts are not available on macOS yet.".into())
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn owned_by_dawsha(window: windows::Win32::Foundation::HWND) -> Result<bool, String> {
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetShellWindow, GetWindowThreadProcessId, IsIconic,
    };
    let mut pid = 0;
    // SAFETY: Windows writes the process id to this local value.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
    }
    // SAFETY: the process id is returned for the foreground window.
    if pid == unsafe { GetCurrentProcessId() } {
        return Err("Choose a window outside Dawsha.".into());
    }
    // SAFETY: these system-owned handles identify the desktop and taskbar windows.
    let shell = unsafe { GetShellWindow() };
    let mut class = [0u16; 256];
    let class_len = unsafe { GetClassNameW(window, &mut class) };
    let class = String::from_utf16_lossy(&class[..usize::try_from(class_len).unwrap_or(0)]);
    if window == shell
        || [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ]
        .iter()
        .any(|name| class.eq_ignore_ascii_case(name))
    {
        return Err("Choose an app window.".into());
    }
    if unsafe { IsIconic(window) }.as_bool() {
        return Err("The window is minimised.".into());
    }
    let process = ProcessHandle(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
            .map_err(|_| "Windows could not check the window owner.".to_owned())?,
    );
    let mut exe = vec![0u16; 32768];
    let mut length = exe.len() as u32;
    // SAFETY: the process handle is owned by windows-rs; the buffer and size are live and bounded.
    let query = unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(exe.as_mut_ptr()),
            &mut length,
        )
    };
    if query.is_err() {
        return Err("Windows could not check the window owner.".into());
    }
    let target = String::from_utf16_lossy(&exe[..length as usize]);
    let current_program = std::env::current_exe()
        .map_err(|_| "Windows could not check the window owner.".to_owned())?;
    let current_name = current_program
        .file_name()
        .ok_or("Windows could not check the window owner.")?
        .to_string_lossy();
    let same_program = target.rsplit(['\\', '/']).next().is_some_and(|file| {
        file.to_ascii_lowercase().starts_with("dawsha") || file.eq_ignore_ascii_case(&current_name)
    });
    Ok(same_program)
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct CaptureBounds {
    width: u32,
    height: u32,
    frame_width: u32,
    frame_height: u32,
    crop_left: u32,
    crop_top: u32,
    bytes: usize,
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn capture_bounds(window: windows::Win32::Foundation::HWND) -> Result<CaptureBounds, String> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    let mut frame = RECT::default();
    // SAFETY: DWM writes the extended frame rectangle into this local value.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut frame as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .map_err(|_| "Windows could not read the window size.".to_owned())?;
    let mut outer = RECT::default();
    unsafe { GetWindowRect(window, &mut outer) }
        .map_err(|_| "Windows could not read the window size.".to_owned())?;
    let frame_width = frame.right - frame.left;
    let frame_height = frame.bottom - frame.top;
    let outer_width = outer.right - outer.left;
    let outer_height = outer.bottom - outer.top;
    if frame_width <= 0 || frame_height <= 0 || outer_width <= 0 || outer_height <= 0 {
        return Err("The window has no size to capture.".into());
    }
    let width =
        u32::try_from(outer_width).map_err(|_| "The window is too large to capture.".to_owned())?;
    let height = u32::try_from(outer_height)
        .map_err(|_| "The window is too large to capture.".to_owned())?;
    let frame_width =
        u32::try_from(frame_width).map_err(|_| "The window is too large to capture.".to_owned())?;
    let frame_height = u32::try_from(frame_height)
        .map_err(|_| "The window is too large to capture.".to_owned())?;
    let crop_left = u32::try_from(frame.left - outer.left)
        .map_err(|_| "The window has no size to capture.".to_owned())?;
    let crop_top = u32::try_from(frame.top - outer.top)
        .map_err(|_| "The window has no size to capture.".to_owned())?;
    let bytes = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|n| n.checked_mul(4))
        .filter(|n| *n <= 256 * 1024 * 1024)
        .ok_or_else(|| "The window is too large to capture.".to_owned())?;
    Ok(CaptureBounds {
        width,
        height,
        frame_width,
        frame_height,
        crop_left,
        crop_top,
        bytes,
    })
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn may_capture(window: windows::Win32::Foundation::HWND) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowDisplayAffinity;

    let mut affinity = 0u32;
    // SAFETY: Windows writes the display-affinity value into this local integer.
    unsafe { GetWindowDisplayAffinity(window, &mut affinity) }
        .map_err(|_| "Windows could not check capture permission.".to_owned())?;
    if affinity != 0 {
        return Err("This window does not allow capture.".into());
    }
    Ok(())
}

/// Captures the foreground application window after privacy and ownership checks.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn foreground_picture() -> Result<WindowPicture, String> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    // SAFETY: Windows returns the foreground handle without reading window text.
    let window = unsafe { GetForegroundWindow() };
    if window.0.is_null() {
        return Err("There is no window to capture.".into());
    }
    if owned_by_dawsha(window)? {
        return Err("Choose a window outside Dawsha.".into());
    }
    may_capture(window)?;
    let bounds = capture_bounds(window)?;
    draw_window(window, bounds)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn draw_window(
    window: windows::Win32::Foundation::HWND,
    bounds: CaptureBounds,
) -> Result<WindowPicture, String> {
    use std::ffi::c_void;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, GetDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::PW_RENDERFULLCONTENT;

    let CaptureBounds {
        width,
        height,
        frame_width,
        frame_height,
        crop_left,
        crop_top,
        bytes,
    } = bounds;
    // SAFETY: each owned device context and bitmap is released by its Drop implementation.
    let screen = ScreenDc(unsafe { GetDC(None) });
    if (screen.0).0.is_null() {
        return Err("Windows could not prepare the picture.".into());
    }
    let memory = MemoryDc(unsafe { CreateCompatibleDC(Some(screen.0)) });
    let mut bits: *mut c_void = std::ptr::null_mut();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let bitmap_result =
        unsafe { CreateDIBSection(Some(screen.0), &info, DIB_RGB_COLORS, &mut bits, None, 0) };
    let result = (|| {
        if (memory.0).0.is_null() {
            return Err("Windows could not prepare the picture.".to_owned());
        }
        let bitmap: HBITMAP = *bitmap_result
            .as_ref()
            .map_err(|_| "Windows could not prepare the picture.".to_owned())?;
        let bitmap = Dib(bitmap);
        if bits.is_null() {
            return Err("Windows could not prepare the picture.".into());
        }
        let previous = unsafe { SelectObject(memory.0, bitmap.0.into()) };
        let _selection = Selection {
            dc: memory.0,
            previous,
        };
        // SAFETY: both handles are live, and PrintWindow writes only into our bounded DIB.
        let printed =
            unsafe { PrintWindow(window, memory.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) }
                .as_bool();
        let result = if !printed {
            Err("Windows could not capture that window.".into())
        } else {
            let source = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), bytes) };
            let Some(mut rgba) = crop_pixels(
                source,
                width,
                height,
                crop_left,
                crop_top,
                frame_width,
                frame_height,
            ) else {
                return Err("Windows returned a window picture with no frame.".into());
            };
            if rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0)
            {
                Err("Windows returned a blank window picture.".into())
            } else {
                for pixel in rgba.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                    pixel[3] = 255;
                }
                Ok(WindowPicture {
                    width: frame_width,
                    height: frame_height,
                    rgba,
                })
            }
        };
        result
    })();
    result
}

#[cfg(not(windows))]
pub fn foreground_picture() -> Result<WindowPicture, String> {
    Err("Window pictures are not available on macOS yet.".into())
}

#[cfg(test)]
mod tests {
    use super::crop_pixels;

    #[test]
    fn crops_the_requested_frame_from_the_outer_window() {
        let pixels: Vec<u8> = (0..4 * 3 * 2).map(|byte| byte as u8).collect();
        assert_eq!(
            crop_pixels(&pixels, 3, 2, 1, 0, 2, 2),
            Some(vec![
                4, 5, 6, 7, 8, 9, 10, 11, 16, 17, 18, 19, 20, 21, 22, 23
            ])
        );
        assert_eq!(crop_pixels(&pixels, 3, 2, 2, 1, 2, 1), None);
    }
}
