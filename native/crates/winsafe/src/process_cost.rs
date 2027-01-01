//! Processor time of a process, ending a process that is still the one it was, and a thread that stays out of the way.

#[cfg(windows)]
use crate::TreeProcess;
use std::collections::{HashMap, HashSet};

/// The processor time a process has used, in 100-nanosecond ticks. None when it cannot be inspected.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn cpu_ticks(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let whole =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // SAFETY: the handle is used only while open and closed once; GetProcessTimes writes four live locals.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        let read = GetProcessTimes(handle, created, exited, kernel, user);
        let _ = CloseHandle(handle);
        read.ok()?;
        Some(whole(times[2]) + whole(times[3]))
    }
}

/// Ends `process` only while its pid still names the process created at that time, checked on the handle that ends it.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn terminate(process: &TreeProcess) -> bool {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE,
    };
    // SAFETY: one handle is opened, asked for its creation time, ended when it matches and closed once.
    unsafe {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE;
        let Ok(handle) = OpenProcess(access, false, process.pid) else {
            return false;
        };
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        let same = GetProcessTimes(handle, created, exited, kernel, user).is_ok()
            && (u64::from(times[0].dwHighDateTime) << 32 | u64::from(times[0].dwLowDateTime))
                == process.created;
        let ended = same && TerminateProcess(handle, 1).is_ok();
        let _ = CloseHandle(handle);
        ended
    }
}

/// Lowers the current thread's processor and disk priority until it ends.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn background_thread() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
    };
    // SAFETY: the pseudo handle of the calling thread needs no closing and the value is a documented constant.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

/// The processor time each of `pids` has used, in 100-nanosecond ticks.
#[cfg(windows)]
pub fn cpu_ticks_of(pids: &HashSet<u32>) -> HashMap<u32, u64> {
    pids.iter()
        .filter_map(|pid| Some((*pid, cpu_ticks(*pid)?)))
        .collect()
}

/// The processor time each of `pids` has used, in 100-nanosecond ticks, from one `ps`.
#[cfg(unix)]
pub fn cpu_ticks_of(pids: &HashSet<u32>) -> HashMap<u32, u64> {
    let mut ticks = crate::unix_processes::cpu_ticks();
    ticks.retain(|pid, _| pids.contains(pid));
    ticks
}

/// Outside Windows the thread keeps its priority.
#[cfg(not(windows))]
pub fn background_thread() {}
