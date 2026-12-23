//! A time limit for reading a named pipe, which Windows does not offer for ordinary reads.

use std::os::windows::io::{AsHandle, AsRawHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::PeekNamedPipe;

const LOOK_EVERY: Duration = Duration::from_millis(5);

/// Waits until `pipe` has something to read. False when nothing came before `until`, or the other end is gone.
#[allow(unsafe_code)]
pub fn has_data_before(pipe: &impl AsHandle, until: Instant) -> bool {
    let handle = pipe.as_handle();
    loop {
        let mut waiting = 0u32;
        // SAFETY: the handle is borrowed, so it stays open for the call; the only thing written is the local u32.
        let looked = unsafe {
            PeekNamedPipe(
                HANDLE(handle.as_raw_handle()),
                None,
                0,
                None,
                Some(&mut waiting),
                None,
            )
        };
        if looked.is_err() {
            return false;
        }
        if waiting > 0 {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(LOOK_EVERY);
    }
}
