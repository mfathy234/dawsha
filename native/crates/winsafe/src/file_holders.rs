//! Names the processes that hold a file open now, through the Restart Manager (RmRegisterResources, RmGetList). Nothing is
//! ever restarted or closed here.

/// The ids of the processes that have `path` open. None when Windows could not tell.
#[cfg(windows)]
pub fn file_holders(path: &std::path::Path) -> Option<Vec<u32>> {
    windows_holders::read(path)
}

/// Outside Windows nothing is known about who holds a file.
#[cfg(not(windows))]
pub fn file_holders(_path: &std::path::Path) -> Option<Vec<u32>> {
    None
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_holders {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::RestartManager::{
        RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
        RM_PROCESS_INFO,
    };

    /// A log is held by one program; more than this many is not an answer worth having.
    const HOLDERS_MAX: usize = 16;

    /// A Restart Manager session, ended exactly once when dropped.
    struct Session(u32);

    impl Drop for Session {
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful RmStartSession call and is ended only here.
            let _ = unsafe { RmEndSession(self.0) };
        }
    }

    pub(super) fn read(path: &Path) -> Option<Vec<u32>> {
        let mut handle = 0u32;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: the call writes the handle and a key of CCH_RM_SESSION_KEY characters with its end mark into live locals.
        let started = unsafe { RmStartSession(&mut handle, None, PWSTR(key.as_mut_ptr())) };
        if started != ERROR_SUCCESS {
            return None;
        }
        let session = Session(handle);
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let files = [PCWSTR(wide.as_ptr())];
        // SAFETY: `files` names one zero-terminated string that outlives the call.
        let registered = unsafe { RmRegisterResources(session.0, Some(&files), None, None) };
        if registered != ERROR_SUCCESS {
            return None;
        }
        let mut found = [RM_PROCESS_INFO::default(); HOLDERS_MAX];
        let (mut needed, mut count, mut reasons) = (0u32, HOLDERS_MAX as u32, 0u32);
        // SAFETY: `found` has room for `count` entries, and the call writes at most that many.
        let listed = unsafe {
            RmGetList(
                session.0,
                &mut needed,
                &mut count,
                Some(found.as_mut_ptr()),
                &mut reasons,
            )
        };
        if listed != ERROR_SUCCESS {
            return None;
        }
        let count = usize::try_from(count).ok()?.min(HOLDERS_MAX);
        Some(
            found[..count]
                .iter()
                .map(|one| one.Process.dwProcessId)
                .collect(),
        )
    }
}
