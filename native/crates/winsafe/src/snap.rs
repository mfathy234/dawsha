//! Safe hotkey and foreground-window capture calls for Snap.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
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
    unsafe {
        PeekMessageW(&mut queued, None, 0, 0, PM_NOREMOVE);
    }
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
        Err("Window shortcuts are only available on Windows.".into())
    }
}

/// Captures the foreground application window after privacy and ownership checks.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn foreground_picture() -> Result<WindowPicture, String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::Storage::Xps::PrintWindow;
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetForegroundWindow, GetShellWindow, GetWindowDisplayAffinity,
        GetWindowThreadProcessId, IsIconic, PW_RENDERFULLCONTENT,
    };

    // SAFETY: these calls return a foreground HWND and current process id without reading window text.
    let window = unsafe { GetForegroundWindow() };
    if window.0.is_null() {
        return Err("There is no window to capture.".into());
    }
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
    let taskbar =
        unsafe { FindWindowW(windows::core::w!("Shell_TrayWnd"), None).unwrap_or_default() };
    let desktop = unsafe { FindWindowW(windows::core::w!("Progman"), None).unwrap_or_default() };
    let worker = unsafe { FindWindowW(windows::core::w!("WorkerW"), None).unwrap_or_default() };
    if window == shell || window == taskbar || window == desktop || window == worker {
        return Err("Choose an app window.".into());
    }
    if unsafe { IsIconic(window) }.as_bool() {
        return Err("The window is minimised.".into());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|_| "Windows could not check the window owner.".to_owned())?;
    let mut exe = vec![0u16; 32768];
    let mut length = exe.len() as u32;
    // SAFETY: the process handle is owned by windows-rs; the buffer and size are live and bounded.
    let query = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(exe.as_mut_ptr()),
            &mut length,
        )
    };
    if query.is_err() {
        // SAFETY: OpenProcess returned this owned process handle.
        unsafe {
            CloseHandle(process).ok();
        }
        return Err("Windows could not check the window owner.".into());
    }
    let target = String::from_utf16_lossy(&exe[..length as usize]);
    // SAFETY: OpenProcess returned this owned process handle.
    unsafe {
        CloseHandle(process).ok();
    }
    let current_program = std::env::current_exe()
        .map_err(|_| "Windows could not check the window owner.".to_owned())?;
    let current_name = current_program
        .file_name()
        .ok_or("Windows could not check the window owner.")?
        .to_string_lossy();
    let same_program = target
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case(&current_name));
    if same_program {
        return Err("Choose a window outside Dawsha.".into());
    }
    let mut affinity = 0u32;
    // SAFETY: Windows writes the display-affinity value to this local integer.
    unsafe { GetWindowDisplayAffinity(window, &mut affinity) }
        .map_err(|_| "Windows could not check capture permission.".to_owned())?;
    if affinity != 0 {
        return Err("This window does not allow capture.".into());
    }
    let mut rect = RECT::default();
    // SAFETY: DWM writes the documented extended frame rectangle to this local value.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .map_err(|_| "Windows could not read the window size.".to_owned())?;
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width <= 0 || height <= 0 {
        return Err("The window has no size to capture.".into());
    }
    let width =
        u32::try_from(width).map_err(|_| "The window is too large to capture.".to_owned())?;
    let height =
        u32::try_from(height).map_err(|_| "The window is too large to capture.".to_owned())?;
    let bytes = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|n| n.checked_mul(4))
        .filter(|n| *n <= 256 * 1024 * 1024)
        .ok_or_else(|| "The window is too large to capture.".to_owned())?;
    // SAFETY: GetDC is paired with ReleaseDC and the memory DC and bitmap are freed below on every path.
    let screen = unsafe { GetDC(None) };
    if screen.0.is_null() {
        return Err("Windows could not prepare the picture.".into());
    }
    let memory = unsafe { CreateCompatibleDC(Some(screen)) };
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
        unsafe { CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0) };
    let result = (|| {
        if memory.0.is_null() {
            return Err("Windows could not prepare the picture.".to_owned());
        }
        let bitmap: HBITMAP = *bitmap_result
            .as_ref()
            .map_err(|_| "Windows could not prepare the picture.".to_owned())?;
        if bits.is_null() {
            return Err("Windows could not prepare the picture.".into());
        }
        let previous = unsafe { SelectObject(memory, bitmap.into()) };
        // SAFETY: both handles are live, and PrintWindow writes only into our bounded DIB.
        let printed = unsafe { PrintWindow(window, memory, PW_RENDERFULLCONTENT.into()) }.as_bool();
        let result = if !printed {
            Err("Windows could not capture that window.".into())
        } else {
            let mut rgba = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), bytes) }.to_vec();
            if rgba
                .chunks_exact(4)
                .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0)
            {
                Err("Windows returned a blank window picture.".into())
            } else {
                for pixel in rgba.chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                    pixel[3] = 255;
                }
                Ok(WindowPicture {
                    width,
                    height,
                    rgba,
                })
            }
        };
        unsafe {
            SelectObject(memory, previous);
        }
        result
    })();
    if let Ok(bitmap) = bitmap_result {
        unsafe {
            DeleteObject(bitmap.into());
        }
    }
    if !memory.0.is_null() {
        unsafe {
            DeleteDC(memory);
        }
    }
    unsafe {
        windows::Win32::Graphics::Gdi::ReleaseDC(None, screen);
    }
    result
}

#[cfg(not(windows))]
pub fn foreground_picture() -> Result<WindowPicture, String> {
    Err("Window pictures are only available on Windows.".into())
}
