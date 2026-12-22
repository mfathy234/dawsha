//! Windows idle, input desktop and resume sampling behind a replaceable source.

use std::time::Instant;

/// System facts used by the desktop's away watcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceFacts {
    /// Seconds since the last keyboard or mouse input.
    pub idle_seconds: u64,
    /// Whether the active input desktop is the Windows lock desktop.
    pub locked: bool,
    /// Whether the system resumed from a sleep interval since the previous sample.
    pub suspended: bool,
}

/// A replaceable source for live presence facts.
pub trait PresenceSource {
    /// Reads one sample or returns a user-readable error.
    fn read(&mut self) -> Result<PresenceFacts, String>;
}

/// Reads the local Windows session without consulting the real user profile or data folders.
#[derive(Default)]
pub struct SystemPresenceSource {
    previous: Option<(u64, Instant)>,
}

impl PresenceSource for SystemPresenceSource {
    #[allow(clippy::map_or_identity)]
    fn read(&mut self) -> Result<PresenceFacts, String> {
        #[cfg(windows)]
        {
            let (idle_seconds, locked, uptime) = windows_sample()?;
            let now = Instant::now();
            let suspended = self.previous.is_some_and(|(before, at)| {
                let system_elapsed = uptime.saturating_sub(before);
                let monotonic_elapsed = u64::try_from(now.duration_since(at).as_millis())
                    .map_or(u64::MAX, |value| value);
                system_elapsed > monotonic_elapsed.saturating_add(10_000)
            });
            self.previous = Some((uptime, now));
            Ok(PresenceFacts {
                idle_seconds,
                locked,
                suspended,
            })
        }
        #[cfg(not(windows))]
        {
            Ok(PresenceFacts {
                idle_seconds: 0,
                locked: false,
                suspended: false,
            })
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn windows_sample() -> Result<(u64, bool, u64), String> {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    // SAFETY: GetTickCount64 has no pointer arguments and returns the system uptime.
    let uptime = unsafe { GetTickCount64() };
    Ok((idle_seconds(uptime)?, locked_state()?, uptime))
}

#[cfg(windows)]
#[allow(unsafe_code)]
#[allow(clippy::map_or_identity)]
fn idle_seconds(uptime: u64) -> Result<u64, String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut input = LASTINPUTINFO {
        cbSize: u32::try_from(std::mem::size_of::<LASTINPUTINFO>())
            .map_err(|_| "Windows could not read input activity.".to_string())?,
        dwTime: 0,
    };
    // SAFETY: Windows writes the documented LASTINPUTINFO structure to this live local value.
    if !unsafe { GetLastInputInfo(&mut input) }.as_bool() {
        return Err("Windows could not read input activity.".to_string());
    }
    let current = u32::try_from(uptime % (u64::from(u32::MAX) + 1))
        .map_err(|_| "Windows could not read input activity.".to_string())?;
    Ok(u64::from(current.wrapping_sub(input.dwTime)) / 1000)
}

#[cfg(windows)]
#[allow(unsafe_code)]
#[allow(clippy::map_or_identity)]
fn locked_state() -> Result<bool, String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_CONTROL_FLAGS,
        DESKTOP_READOBJECTS, UOI_NAME,
    };
    // SAFETY: OpenInputDesktop returns a handle that is closed below after its name is read.
    let desktop = unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) }
        .map_err(|_| "Windows could not read the session lock state.".to_string())?;
    let mut needed = 0u32;
    // SAFETY: The null buffer requests only the required byte count, as documented by the API.
    let _ = unsafe {
        GetUserObjectInformationW(HANDLE(desktop.0), UOI_NAME, None, 0, Some(&mut needed))
    };
    let word_count = usize::try_from(needed / 2)
        .map_or(0, |value| value)
        .saturating_add(1);
    let mut name = vec![0u16; word_count];
    // SAFETY: `name` is writable for the requested buffer length, and the desktop handle is valid.
    let read = unsafe {
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            needed,
            Some(&mut needed),
        )
    };
    // SAFETY: This handle was returned by OpenInputDesktop and has not been closed yet.
    let closed = unsafe { CloseDesktop(desktop) };
    if read.is_err() || closed.is_err() {
        return Err("Windows could not read the session lock state.".to_string());
    }
    let end = name
        .iter()
        .position(|unit| *unit == 0)
        .map_or(name.len(), |value| value);
    let desktop_name = String::from_utf16_lossy(&name[..end]);
    Ok(desktop_name.eq_ignore_ascii_case("Winlogon"))
}
