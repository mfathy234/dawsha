//! Safe, narrow access to Windows DPAPI for application encryption keys, the listening TCP table, and process trees.

pub mod listening_tcp;
pub mod process_tree;

pub use listening_tcp::{listening_tcp, ListeningTcp};
pub use process_tree::{is_running, process_tree, TreeProcess};

/// Protects bytes with the current Windows user's DPAPI key.
#[cfg(windows)]
pub fn protect(input: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(input, true)
}

/// Unprotects bytes with the current Windows user's DPAPI key.
#[cfg(windows)]
pub fn unprotect(input: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(input, false)
}

/// Returns an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn protect(_input: &[u8]) -> Result<Vec<u8>, String> {
    Err("Saved account encryption is available only on Windows.".to_string())
}

/// Returns an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn unprotect(_input: &[u8]) -> Result<Vec<u8>, String> {
    Err("Saved account encryption is available only on Windows.".to_string())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn dpapi(input: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };
    let input_len =
        u32::try_from(input.len()).map_err(|_| "The encrypted key is too large.".to_string())?;
    let source = CRYPT_INTEGER_BLOB {
        cbData: input_len,
        pbData: input.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `source` borrows the live `input` slice for the duration of the call, and DPAPI only reads it.
    // On success DPAPI initializes `output` with `cbData` bytes at `pbData`, which are copied out below and then
    // released exactly once with LocalFree, whose return value is checked (null means the buffer was freed).
    unsafe {
        let result = if protect {
            CryptProtectData(&source, None, None, None, None, 0, &mut output)
        } else {
            CryptUnprotectData(&source, None, None, None, None, 0, &mut output)
        };
        if result.is_err() {
            return Err(if protect {
                "Windows could not protect the account key.".to_string()
            } else {
                "Windows could not unlock the saved account key.".to_string()
            });
        }
        let bytes = if output.cbData == 0 || output.pbData.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        let freed = LocalFree(Some(HLOCAL(output.pbData.cast())));
        if !freed.0.is_null() {
            return Err("Windows could not release a temporary key buffer.".to_string());
        }
        Ok(bytes)
    }
}

/// Whether a process is running, as Node's `process.kill(pid, 0)` reports it on Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    /// The process is running.
    Alive,
    /// Windows refused to open the process, so it exists but cannot be inspected.
    Denied,
    /// No such process, or it has exited.
    Dead,
}

/// Reports whether process `pid` is running.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn liveness(pid: u32) -> Liveness {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return Liveness::Dead;
    }
    // SAFETY: OpenProcess takes plain values. A handle it returns is used only for
    // GetExitCodeProcess, which writes into a local u32, and is closed exactly once.
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => handle,
            Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                return Liveness::Denied
            }
            Err(_) => return Liveness::Dead,
        };
        let mut code = 0u32;
        let read = GetExitCodeProcess(handle, &mut code);
        let _ = CloseHandle(handle);
        match read {
            Ok(()) if code == STILL_ACTIVE.0 as u32 => Liveness::Alive,
            Ok(()) => Liveness::Dead,
            Err(_) => Liveness::Denied,
        }
    }
}

/// Outside Windows every process counts as running; the app ships on Windows only.
#[cfg(not(windows))]
pub fn liveness(_pid: u32) -> Liveness {
    Liveness::Alive
}

/// Whether Windows asks apps to keep motion down ("Animation effects" off in Settings >
/// Accessibility > Visual effects).
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn reduced_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut animate = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into the pointer we pass, which points
    // at a live local of that type.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animate as *mut windows::core::BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && !animate.as_bool()
}

/// Outside Windows there is no setting to read.
#[cfg(not(windows))]
pub fn reduced_motion() -> bool {
    false
}

/// Whole seconds since the last key press or pointer move anywhere in this Windows session.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn idle_seconds() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO {
        cbSize: u32::try_from(std::mem::size_of::<LASTINPUTINFO>()).unwrap_or(0),
        dwTime: 0,
    };
    // SAFETY: the pointer is to a live local whose size field is set as the call requires.
    let read = unsafe { GetLastInputInfo(&mut last) };
    if !read.as_bool() {
        return 0;
    }
    // SAFETY: GetTickCount takes no arguments and cannot fail.
    let now = unsafe { GetTickCount() };
    u64::from(now.wrapping_sub(last.dwTime) / 1000)
}

/// Outside Windows there is nothing to read.
#[cfg(not(windows))]
pub fn idle_seconds() -> u64 {
    0
}
