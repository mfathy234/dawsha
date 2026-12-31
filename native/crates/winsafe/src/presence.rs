//! Idle, lock and resume sampling behind a replaceable source.

/// System facts used by the desktop's away watcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceFacts {
    /// Seconds since the last keyboard or mouse input.
    pub idle_seconds: u64,
    /// Whether the screen is locked: on Windows the lock desktop has the input.
    pub locked: bool,
    /// Whether the system resumed from a sleep interval since the previous sample.
    pub suspended: bool,
}

/// The error Windows gives for the input desktop while the PC is locked.
pub const ACCESS_DENIED: i32 = i32::from_ne_bytes(0x8007_0005_u32.to_ne_bytes());

/// A sleep shorter than this between two samples is only timer noise.
const SLEEP_MIN_MS: u64 = 10_000;

/// Two clocks read together: one counts the time asleep, the other does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clocks {
    /// Milliseconds since the system started, sleep included.
    pub total_ms: u64,
    /// Milliseconds the system was awake since it started.
    pub awake_ms: u64,
}

/// How long the PC slept between two samples; 0 when it did not.
pub fn slept_ms(before: Clocks, now: Clocks) -> u64 {
    let total = now.total_ms.saturating_sub(before.total_ms);
    let slept = total.saturating_sub(now.awake_ms.saturating_sub(before.awake_ms));
    if slept > SLEEP_MIN_MS {
        slept
    } else {
        0
    }
}

/// Whether the PC is locked, from the name of the input desktop or the error code for opening it.
/// Refused access means the lock screen holds the input.
pub fn lock_state(input_desktop: Result<&str, i32>) -> Result<bool, String> {
    match input_desktop {
        Ok(name) => Ok(name.eq_ignore_ascii_case("Winlogon")),
        Err(ACCESS_DENIED) => Ok(true),
        Err(_) => Err("Windows could not read the session lock state.".to_string()),
    }
}

/// A replaceable source for live presence facts.
pub trait PresenceSource {
    /// Reads one sample or returns a user-readable error.
    fn read(&mut self) -> Result<PresenceFacts, String>;
}

/// Reads the local session without consulting the real user profile or data folders.
#[derive(Default)]
pub struct SystemPresenceSource {
    #[cfg(any(windows, target_os = "macos"))]
    previous: Option<Clocks>,
}

impl PresenceSource for SystemPresenceSource {
    fn read(&mut self) -> Result<PresenceFacts, String> {
        #[cfg(any(windows, target_os = "macos"))]
        {
            #[cfg(windows)]
            let (idle_seconds, locked, now) = windows_sample()?;
            #[cfg(target_os = "macos")]
            let (idle_seconds, locked, now) = macos_sample()?;
            let slept = self.previous.map_or(0, |before| slept_ms(before, now));
            self.previous = Some(now);
            Ok(PresenceFacts {
                // Waking the PC resets the input clock, so the sleep counts as time away.
                idle_seconds: idle_seconds.max(slept / 1000),
                locked,
                suspended: slept > 0,
            })
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            Ok(PresenceFacts {
                idle_seconds: 0,
                locked: false,
                suspended: false,
            })
        }
    }
}

/// Whether a Mac is locked, from two values of its session. macOS leaves the first out while the screen is not locked.
/// Another person's session at the screen counts as locked, as it does on Windows.
#[cfg(target_os = "macos")]
fn mac_locked(screen_locked: Option<bool>, at_screen: Option<bool>) -> bool {
    screen_locked == Some(true) || at_screen == Some(false)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn macos_sample() -> Result<(u64, bool, Clocks), String> {
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
    use objc2_core_graphics::{
        CGEventSource, CGEventSourceStateID, CGEventType, CGSessionCopyCurrentDictionary,
    };
    /// kCGAnyInputEventType
    const ANY_INPUT: CGEventType = CGEventType(u32::MAX);

    let session = CGSessionCopyCurrentDictionary()
        .ok_or_else(|| "macOS could not read the session lock state.".to_string())?;
    // SAFETY: the keys of this dictionary are texts, and any Core Foundation value is a CFType.
    let session: CFRetained<CFDictionary<CFString, CFType>> =
        unsafe { CFRetained::cast_unchecked(session) };
    let flag = |name: &'static str| {
        let value = session.get(&CFString::from_static_str(name))?;
        value.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
    };
    let locked = mac_locked(
        flag("CGSSessionScreenIsLocked"),
        flag("kCGSSessionOnConsoleKey"),
    );
    let idle = CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::CombinedSessionState,
        ANY_INPUT,
    );
    let milliseconds = |clock| {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: the call writes one live local; both clocks exist since macOS 10.12.
        if unsafe { libc::clock_gettime(clock, &mut time) } != 0 {
            return Err("macOS could not read how long it has been awake.".to_string());
        }
        Ok(time.tv_sec.unsigned_abs() * 1000 + time.tv_nsec.unsigned_abs() / 1_000_000)
    };
    let clocks = Clocks {
        total_ms: milliseconds(libc::CLOCK_MONOTONIC_RAW)?,
        awake_ms: milliseconds(libc::CLOCK_UPTIME_RAW)?,
    };
    let idle = std::time::Duration::try_from_secs_f64(idle)
        .map_err(|_| "macOS could not read input activity.".to_string())?;
    Ok((idle.as_secs(), locked, clocks))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{mac_locked, PresenceSource, SystemPresenceSource};

    #[test]
    fn a_locked_screen_and_another_persons_session_count_as_locked() {
        assert!(!mac_locked(None, Some(true)));
        assert!(!mac_locked(Some(false), None));
        assert!(mac_locked(Some(true), Some(true)));
        assert!(mac_locked(None, Some(false)));
    }

    #[test]
    fn a_sample_is_sane_and_no_sleep_is_seen_between_two() {
        let mut source = SystemPresenceSource::default();
        // Without a screen session, as over ssh, there is nothing to sample.
        let Ok(first) = source.read() else {
            return;
        };
        assert!(first.idle_seconds < 60 * 60 * 24 * 365);
        assert!(!source.read().expect("a second sample").suspended);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn windows_sample() -> Result<(u64, bool, Clocks), String> {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
    // SAFETY: GetTickCount64 has no pointer arguments and returns the system uptime.
    let total_ms = unsafe { GetTickCount64() };
    let mut awake = 0u64;
    // SAFETY: Windows writes one u64 to this live local value.
    if !unsafe { QueryUnbiasedInterruptTime(&mut awake) }.as_bool() {
        return Err("Windows could not read how long it has been awake.".to_string());
    }
    let clocks = Clocks {
        total_ms,
        // The counter is in units of 100 nanoseconds.
        awake_ms: awake / 10_000,
    };
    Ok((idle_seconds(total_ms)?, locked_state()?, clocks))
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
    let opened = unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) };
    let desktop = match opened {
        Ok(desktop) => desktop,
        Err(error) => return lock_state(Err(error.code().0)),
    };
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
    lock_state(Ok(&desktop_name))
}
