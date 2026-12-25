//! Keeps Windows from sleeping while asked to, behind a replaceable source. The screen may still turn off.

/// What the power state can be asked and told.
pub trait PowerSource {
    /// Whether the PC is plugged in; false when Windows cannot say.
    fn on_mains(&mut self) -> bool;
    /// Holds the PC awake or lets it sleep again. True when the PC is now as asked.
    fn hold(&mut self, awake: bool) -> bool;
}

/// The local PC's power. The hold is a power request, which belongs to no thread and ends when this is dropped.
#[derive(Default)]
pub struct SystemPowerSource {
    #[cfg(windows)]
    request: Option<std::os::windows::io::OwnedHandle>,
}

impl PowerSource for SystemPowerSource {
    fn on_mains(&mut self) -> bool {
        #[cfg(windows)]
        return mains();
        #[cfg(not(windows))]
        false
    }

    fn hold(&mut self, awake: bool) -> bool {
        #[cfg(windows)]
        {
            if !awake {
                self.request = None;
            } else if self.request.is_none() {
                self.request = system_required();
            }
            self.request.is_some() == awake
        }
        #[cfg(not(windows))]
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
