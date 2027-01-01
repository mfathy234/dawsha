//! Keeps the computer from sleeping while asked to, behind a replaceable source. The screen may still turn off.

/// What the power state can be asked and told.
pub trait PowerSource {
    /// Whether the PC is plugged in; false when the system cannot say.
    fn on_mains(&mut self) -> bool;
    /// Holds the PC awake or lets it sleep again. True when the PC is now as asked.
    fn hold(&mut self, awake: bool) -> bool;
}

/// The local PC's power. The hold is a power request on Windows and a power assertion on macOS; both belong to no thread
/// and end when this is dropped.
#[derive(Default)]
pub struct SystemPowerSource {
    #[cfg(windows)]
    request: Option<std::os::windows::io::OwnedHandle>,
    #[cfg(target_os = "macos")]
    request: Option<macos::Assertion>,
}

impl PowerSource for SystemPowerSource {
    fn on_mains(&mut self) -> bool {
        #[cfg(windows)]
        return mains();
        #[cfg(target_os = "macos")]
        return macos::mains();
        #[cfg(not(any(windows, target_os = "macos")))]
        false
    }

    fn hold(&mut self, awake: bool) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        {
            if !awake {
                self.request = None;
            } else if self.request.is_none() {
                #[cfg(windows)]
                let request = system_required();
                #[cfg(target_os = "macos")]
                let request = macos::Assertion::new();
                self.request = request;
            }
            self.request.is_some() == awake
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        !awake
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn mains() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: Windows writes the documented structure to this live local value.
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.ACLineStatus == 1
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn system_required() -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::core::PWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Power::{
        PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
    };
    use windows::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
    };
    let mut reason: Vec<u16> = "Dawsha: agents are working\0".encode_utf16().collect();
    let context = REASON_CONTEXT {
        Version: 0,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: PWSTR(reason.as_mut_ptr()),
        },
    };
    // SAFETY: The context and the text it points to live through the call, which copies them.
    let handle = unsafe { PowerCreateRequest(&context) }.ok()?;
    // SAFETY: The handle was just created and nothing else owns it, so it is closed exactly once.
    let request = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    // SAFETY: The handle is open for as long as `request` lives.
    unsafe { PowerSetRequest(HANDLE(request.as_raw_handle()), PowerRequestSystemRequired) }.ok()?;
    Some(request)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos {
    use objc2_core_foundation::{CFRetained, CFString, CFType};
    use std::ptr::NonNull;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(
            kind: &CFString,
            level: u32,
            name: &CFString,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
        fn IOPSCopyPowerSourcesInfo() -> Option<NonNull<CFType>>;
        fn IOPSGetProvidingPowerSourceType(snapshot: &CFType) -> Option<NonNull<CFString>>;
    }

    /// kIOPMAssertionLevelOn
    const LEVEL_ON: u32 = 255;

    /// A hold on the system's idle sleep, let go exactly once when dropped. macOS also ends it with the process.
    pub(super) struct Assertion(u32);

    impl Assertion {
        pub(super) fn new() -> Option<Self> {
            // The display may still turn off, as with the Windows request.
            let kind = CFString::from_static_str("PreventUserIdleSystemSleep");
            let name = CFString::from_static_str("Dawsha: agents are working");
            let mut id = 0;
            // SAFETY: both texts live through the call, which writes the id into a live local.
            let made = unsafe { IOPMAssertionCreateWithName(&kind, LEVEL_ON, &name, &mut id) };
            (made == 0).then_some(Self(id))
        }
    }

    impl Drop for Assertion {
        fn drop(&mut self) {
            // SAFETY: the id came from a successful create call and is released only here.
            let _ = unsafe { IOPMAssertionRelease(self.0) };
        }
    }

    /// A battery and a UPS both answer with another name.
    pub(super) fn mains() -> bool {
        // SAFETY: the call takes nothing; what it returns is owned by the caller, so it is released once, by `snapshot`.
        let Some(snapshot) =
            (unsafe { IOPSCopyPowerSourcesInfo().map(|raw| CFRetained::from_raw(raw)) })
        else {
            return false;
        };
        // SAFETY: the snapshot is live, and the constant text returned is valid for as long as it is.
        unsafe { IOPSGetProvidingPowerSourceType(&snapshot).map(|name| name.as_ref().to_string()) }
            .is_some_and(|name| name == "AC Power")
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{PowerSource, SystemPowerSource};

    /// This process's sleep assertions, as `pmset` lists them.
    fn held() -> usize {
        let owner = format!("pid {}(", std::process::id());
        let listed = crate::unix_processes::output("/usr/bin/pmset", &["-g", "assertions"]);
        listed
            .expect("pmset answers")
            .lines()
            .filter(|line| line.contains(&owner) && line.contains("PreventUserIdleSystemSleep"))
            .count()
    }

    #[test]
    fn a_hold_is_known_to_macos_until_it_is_let_go() {
        let mut power = SystemPowerSource::default();
        assert_eq!(held(), 0);
        assert!(power.hold(true) && power.hold(true));
        assert_eq!(held(), 1);
        assert!(power.hold(false));
        assert_eq!(held(), 0);
        assert!(power.hold(true));
        drop(power);
        assert_eq!(held(), 0);
    }

    #[test]
    fn mains_agrees_with_pmset() {
        let listed = crate::unix_processes::output("/usr/bin/pmset", &["-g", "ps"]);
        let plugged_in = listed.expect("pmset answers").contains("'AC Power'");
        assert_eq!(SystemPowerSource::default().on_mains(), plugged_in);
    }
}
