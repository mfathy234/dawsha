//! Safe, narrow access to Windows DPAPI for application encryption keys, the listening TCP table, process trees, and the
//! web view calls of the built-in browser.

pub mod agent_processes;
pub mod awake;
pub mod disk;
pub mod file_holders;
pub mod frame;
pub mod leftovers;
pub mod listening_tcp;
#[cfg(target_os = "macos")]
pub mod macos_notice;
#[cfg(windows)]
pub mod pipe;
pub mod presence;
pub mod process_cost;
pub mod process_tree;
pub mod screen;
pub mod shell;
pub mod snap;
pub mod sound;
pub mod taskbar;
#[cfg(unix)]
mod unix_processes;
#[cfg(all(target_os = "macos", feature = "webview"))]
pub mod webkit;
#[cfg(all(windows, feature = "webview"))]
pub mod webview;

pub use awake::{PowerSource, SystemPowerSource};
pub use file_holders::file_holders;
pub use listening_tcp::{listening_tcp, ListeningTcp};
pub use presence::{PresenceFacts, PresenceSource, SystemPresenceSource};
pub use process_tree::{is_running, process_exists, process_tree, TreeProcess};
pub use screen::keep_on_screen;
pub use shell::{allow_foreground, set_jump_list, JumpEntry};
pub use sound::play_wav;
pub use taskbar::{SystemTaskbar, TaskbarController, TaskbarProgress, TaskbarSink, TaskbarState};
#[cfg(unix)]
pub use unix_processes::{end_tree, end_tree_of};

/// The only process details needed to link a running Claude or Codex worker to a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentProcessEnvironment {
    /// Claude session id inherited from the parent, when present and valid.
    pub claude_session_id: Option<String>,
    /// Codex thread id inherited from the parent, when present and valid.
    pub codex_thread_id: Option<String>,
    /// The worker's current directory.
    pub current_directory: String,
    /// The process creation time.
    pub started_at: std::time::SystemTime,
}

/// Reads only the two approved agent ids, the current directory and start time from a 64-bit process.
/// On other platforms or when Windows denies access, no process data is returned.
#[cfg(all(windows, target_pointer_width = "64"))]
#[allow(unsafe_code)]
pub fn agent_process_environment(pid: u32) -> Option<AgentProcessEnvironment> {
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, IsWow64Process, OpenProcess, PROCESS_BASIC_INFORMATION,
        PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    if pid == 0 {
        return None;
    }
    // SAFETY: The handle is opened for query and read access, used only for process metadata and
    // bounded ReadProcessMemory calls, and closed once before this function returns.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let answer = (|| {
            let mut wow64 = windows::core::BOOL::default();
            IsWow64Process(handle, std::ptr::addr_of_mut!(wow64)).ok()?;
            if wow64.as_bool() {
                return None;
            }
            let mut basic = PROCESS_BASIC_INFORMATION::default();
            let status = NtQueryInformationProcess(
                handle,
                ProcessBasicInformation,
                (&mut basic as *mut PROCESS_BASIC_INFORMATION).cast(),
                u32::try_from(std::mem::size_of::<PROCESS_BASIC_INFORMATION>()).ok()?,
                std::ptr::null_mut(),
            );
            if status.0 < 0 || basic.PebBaseAddress.is_null() {
                return None;
            }
            let peb = basic.PebBaseAddress.cast::<u8>() as usize;
            let parameters = read_remote::<usize>(handle, peb.checked_add(0x20)?)?;
            if parameters == 0 {
                return None;
            }
            let directory =
                read_remote::<RemoteUnicodeString>(handle, parameters.checked_add(0x38)?)?;
            let environment = read_remote::<usize>(handle, parameters.checked_add(0x80)?)?;
            let environment_size = read_remote::<u32>(handle, parameters.checked_add(0x3f0)?)?;
            if environment == 0 || environment_size == 0 || environment_size > 1024 * 1024 {
                return None;
            }
            let directory = read_remote_utf16(handle, directory.buffer, directory.length)?;
            let byte_count = usize::try_from(environment_size).ok()?;
            let even_byte_count = byte_count - byte_count % 2;
            let mut block = vec![0u16; even_byte_count / 2];
            read_remote_into(handle, environment, &mut block)?;
            let (claude_session_id, codex_thread_id) = worker_ids(&block);
            block.fill(0);
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
            let ticks =
                (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            let unix_ticks = ticks.checked_sub(116_444_736_000_000_000)?;
            let started_at = std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(
                unix_ticks.checked_mul(100)?,
            ))?;
            Some(AgentProcessEnvironment {
                claude_session_id,
                codex_thread_id,
                current_directory: directory,
                started_at,
            })
        })();
        if CloseHandle(handle).is_err() {
            return None;
        }
        answer
    }
}

/// A 32-bit build cannot read the specified 64-bit process parameter layout.
#[cfg(all(windows, not(target_pointer_width = "64")))]
pub fn agent_process_environment(_pid: u32) -> Option<AgentProcessEnvironment> {
    None
}

/// Reports whether a 64-bit Claude or Codex process belongs to this user and runs a non-interactive worker command.
/// The command line is read and classified here and is never returned to callers.
#[cfg(all(windows, target_pointer_width = "64"))]
#[allow(unsafe_code)]
pub fn is_current_user_agent_worker(pid: u32, codex: bool) -> Option<bool> {
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        IsWow64Process, OpenProcess, PROCESS_BASIC_INFORMATION, PROCESS_QUERY_INFORMATION,
        PROCESS_VM_READ,
    };

    if pid == 0 {
        return None;
    }
    // SAFETY: the process handle is owned for this call only and all remote reads are bounded to live local buffers.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let answer = (|| {
            let mut wow64 = windows::core::BOOL::default();
            IsWow64Process(handle, &mut wow64).ok()?;
            if wow64.as_bool() || !same_process_user(handle)? {
                return None;
            }
            let mut basic = PROCESS_BASIC_INFORMATION::default();
            let status = NtQueryInformationProcess(
                handle,
                ProcessBasicInformation,
                (&mut basic as *mut PROCESS_BASIC_INFORMATION).cast(),
                u32::try_from(std::mem::size_of::<PROCESS_BASIC_INFORMATION>()).ok()?,
                std::ptr::null_mut(),
            );
            if status.0 < 0 || basic.PebBaseAddress.is_null() {
                return None;
            }
            let peb = basic.PebBaseAddress as usize;
            let parameters = read_remote::<usize>(handle, peb.checked_add(0x20)?)?;
            if parameters == 0 {
                return None;
            }
            let command =
                read_remote::<RemoteUnicodeString>(handle, parameters.checked_add(0x70)?)?;
            let text = read_remote_utf16(handle, command.buffer, command.length)?;
            Some(crate::agent_processes::is_worker_command(
                if codex {
                    crate::agent_processes::AgentKind::Codex
                } else {
                    crate::agent_processes::AgentKind::Claude
                },
                &text,
            ))
        })();
        let _ = CloseHandle(handle);
        answer
    }
}

/// Outside 64-bit Windows, process command lines are not inspected.
#[cfg(not(all(windows, target_pointer_width = "64")))]
pub fn is_current_user_agent_worker(_pid: u32, _codex: bool) -> Option<bool> {
    None
}

#[cfg(windows)]
#[allow(unsafe_code)]
unsafe fn same_process_user(handle: windows::Win32::Foundation::HANDLE) -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{EqualSid, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn user_sid(token: HANDLE) -> Option<Vec<u64>> {
        use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_USER};
        let mut buffer = vec![0u64; 512];
        let length = u32::try_from(buffer.len().checked_mul(std::mem::size_of::<u64>())?).ok()?;
        let mut needed = 0u32;
        // SAFETY: the buffer is aligned, writable and sized for token information; Windows reports failure if insufficient.
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                length,
                &mut needed,
            )
            .ok()?;
            let user = buffer.as_ptr().cast::<TOKEN_USER>();
            (!(*user).User.Sid.0.is_null()).then_some(buffer)
        }
    }

    let mut current_token = HANDLE::default();
    let mut other_token = HANDLE::default();
    // SAFETY: both token handles are initialized by OpenProcessToken and closed before returning.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut current_token).ok()?;
        let opened = OpenProcessToken(handle, TOKEN_QUERY, &mut other_token);
        if opened.is_err() {
            let _ = CloseHandle(current_token);
            return None;
        }
        let current = user_sid(current_token);
        let other = user_sid(other_token);
        let equal = match (current, other) {
            (Some(current), Some(other)) => {
                let current_sid = (&*current.as_ptr().cast::<TOKEN_USER>()).User.Sid;
                let other_sid = (&*other.as_ptr().cast::<TOKEN_USER>()).User.Sid;
                EqualSid(current_sid, other_sid).is_ok()
            }
            _ => {
                return {
                    let _ = CloseHandle(other_token);
                    let _ = CloseHandle(current_token);
                    None
                }
            }
        };
        let _ = CloseHandle(other_token);
        let _ = CloseHandle(current_token);
        Some(equal)
    }
}

/// Non-Windows builds do not inspect agent processes.
#[cfg(not(windows))]
pub fn agent_process_environment(_pid: u32) -> Option<AgentProcessEnvironment> {
    None
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct RemoteUnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: usize,
}

#[cfg(windows)]
#[allow(unsafe_code)]
unsafe fn read_remote<T: Copy>(
    handle: windows::Win32::Foundation::HANDLE,
    address: usize,
) -> Option<T> {
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let bytes = std::mem::size_of::<T>();
    let mut read = 0usize;
    // SAFETY: `value` points to writable storage of exactly `bytes`; the kernel copies from the
    // target process into that storage. The value is returned only after an exact-length read.
    ReadProcessMemory(
        handle,
        address as *const _,
        value.as_mut_ptr().cast(),
        bytes,
        Some(&mut read),
    )
    .ok()?;
    (read == bytes).then(|| value.assume_init())
}

#[cfg(windows)]
#[allow(unsafe_code)]
unsafe fn read_remote_into(
    handle: windows::Win32::Foundation::HANDLE,
    address: usize,
    output: &mut [u16],
) -> Option<()> {
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    let bytes = output.len().checked_mul(std::mem::size_of::<u16>())?;
    let mut read = 0usize;
    // SAFETY: `output` is live writable storage with `bytes` capacity and the call is accepted
    // only when Windows reports that every requested byte was copied.
    ReadProcessMemory(
        handle,
        address as *const _,
        output.as_mut_ptr().cast(),
        bytes,
        Some(&mut read),
    )
    .ok()?;
    (read == bytes).then_some(())
}

#[cfg(windows)]
#[allow(unsafe_code)]
unsafe fn read_remote_utf16(
    handle: windows::Win32::Foundation::HANDLE,
    address: usize,
    length: u16,
) -> Option<String> {
    if length == 0 || !length.is_multiple_of(2) || length > 32_768 {
        return None;
    }
    let mut value = vec![0u16; usize::from(length) / 2];
    read_remote_into(handle, address, &mut value)?;
    String::from_utf16(&value).ok()
}

#[cfg(windows)]
fn worker_ids(block: &[u16]) -> (Option<String>, Option<String>) {
    let mut claude = None;
    let mut codex = None;
    for entry in block.split(|unit| *unit == 0) {
        let Some(separator) = entry.iter().position(|unit| *unit == u16::from(b'=')) else {
            continue;
        };
        let key = &entry[..separator];
        let value = &entry[separator + 1..];
        let valid = !value.is_empty()
            && value.len() <= 128
            && value.iter().all(|unit| {
                (*unit >= u16::from(b'a') && *unit <= u16::from(b'z'))
                    || (*unit >= u16::from(b'A') && *unit <= u16::from(b'Z'))
                    || (*unit >= u16::from(b'0') && *unit <= u16::from(b'9'))
                    || *unit == u16::from(b'_')
                    || *unit == u16::from(b'-')
            });
        if !valid {
            continue;
        }
        if wide_ascii_eq(key, "CLAUDE_CODE_SESSION_ID") {
            claude = String::from_utf16(value).ok();
        } else if wide_ascii_eq(key, "CODEX_THREAD_ID") {
            codex = String::from_utf16(value).ok();
        }
    }
    (claude, codex)
}

#[cfg(windows)]
fn wide_ascii_eq(input: &[u16], expected: &str) -> bool {
    input.len() == expected.len()
        && input.iter().zip(expected.bytes()).all(|(unit, expected)| {
            u8::try_from(*unit).is_ok_and(|actual| actual.eq_ignore_ascii_case(&expected))
        })
}

/// Protects bytes with the current Windows user's DPAPI key.
#[cfg(windows)]
pub fn protect(input: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(input, true)
}

#[cfg(target_os = "macos")]
mod macos_safe_storage;
#[cfg(target_os = "macos")]
mod macos_secrets;

/// Unprotects a `v10` record Dawsha 1 saved, with its key in the current user's login keychain.
#[cfg(target_os = "macos")]
pub fn unprotect_dawsha_1(record: &[u8]) -> Result<Vec<u8>, String> {
    macos_safe_storage::unprotect(record)
}

/// Protects bytes using the current user's login keychain.
#[cfg(target_os = "macos")]
pub fn protect(input: &[u8]) -> Result<Vec<u8>, String> {
    macos_secrets::protect(input)
}

/// Unprotects bytes using the current user's login keychain.
#[cfg(target_os = "macos")]
pub fn unprotect(input: &[u8]) -> Result<Vec<u8>, String> {
    macos_secrets::unprotect(input)
}

/// Unprotects bytes with the current Windows user's DPAPI key.
#[cfg(windows)]
pub fn unprotect(input: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(input, false)
}

/// Returns an unsupported-platform error outside Windows.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn protect(_input: &[u8]) -> Result<Vec<u8>, String> {
    Err("Saved account encryption is available only on Windows.".to_string())
}

/// Returns an unsupported-platform error outside Windows.
#[cfg(not(any(windows, target_os = "macos")))]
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

/// Whether a Windows high contrast theme is on.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn high_contrast() -> bool {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let size = u32::try_from(std::mem::size_of::<HIGHCONTRASTW>()).unwrap_or(0);
    let mut state = HIGHCONTRASTW {
        cbSize: size,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: SPI_GETHIGHCONTRAST fills the HIGHCONTRASTW we pass, whose size we state.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&mut state as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && state.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Outside Windows there is no setting to read.
#[cfg(not(windows))]
pub fn high_contrast() -> bool {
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

/// Tells open programs, Explorer above all, that the user's environment changed, so new terminals see it.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn broadcast_environment_change() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };
    let name: Vec<u16> = "Environment\0".encode_utf16().collect();
    // SAFETY: the string is nul-terminated and lives until the call returns, which waits for each window
    // or gives up after the timeout.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(name.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            5000,
            None,
        );
    }
}

/// Only Windows has this broadcast.
#[cfg(not(windows))]
pub fn broadcast_environment_change() {}
