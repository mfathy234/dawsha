//! Reads a process and its descendants from one Toolhelp snapshot, and confirms by creation time that a pid still names the same process (CreateToolhelp32Snapshot, GetProcessTimes).

/// One process of a tree: its pid and its creation time, which tells a reused pid apart from the original process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TreeProcess {
    /// The process id.
    pub pid: u32,
    /// The creation time in 100-nanosecond FILETIME ticks.
    pub created: u64,
}

/// One process in a system Toolhelp snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessEntry {
    /// The process id.
    pub pid: u32,
    /// The parent process id captured by Toolhelp.
    pub parent_pid: u32,
    /// Process creation time, absent when Windows denied the limited query.
    pub created: Option<u64>,
    /// Executable basename from Toolhelp.
    pub image: String,
}

/// Reads the process ids, parent ids and executable basenames from one Toolhelp snapshot.
#[cfg(windows)]
pub fn process_snapshot() -> Option<Vec<ProcessEntry>> {
    windows_tree::process_entries()
}

/// Reads the same from `ps`.
#[cfg(unix)]
pub fn process_snapshot() -> Option<Vec<ProcessEntry>> {
    let rows = crate::unix_processes::rows();
    (!rows.is_empty()).then(|| rows.iter().map(|row| row.entry()).collect())
}

/// The process `pid` and every descendant of it, root first. Empty when the root cannot be inspected.
#[cfg(windows)]
pub fn process_tree(pid: u32) -> Vec<TreeProcess> {
    use windows_tree::{children_of, identity, parent_links};
    let Some(root) = identity(pid) else {
        return Vec::new();
    };
    let links = parent_links();
    let mut tree = vec![root];
    let mut next = 0;
    while next < tree.len() {
        let parent = tree[next];
        for child_pid in children_of(&links, parent.pid) {
            if tree.iter().any(|known| known.pid == child_pid) {
                continue;
            }
            if let Some(child) = identity(child_pid).filter(|child| child.created >= parent.created)
            {
                tree.push(child);
            }
        }
        next += 1;
    }
    tree
}

/// The process `pid` and every descendant of it, root first. Empty when there is no such process.
#[cfg(unix)]
pub fn process_tree(pid: u32) -> Vec<TreeProcess> {
    let rows = crate::unix_processes::rows();
    let root = rows.iter().find(|row| row.process.pid == pid);
    root.map_or_else(Vec::new, |root| {
        crate::unix_processes::below(&rows, &[root.process])
            .iter()
            .map(|row| row.process)
            .collect()
    })
}

/// Whether `process` is still running as the same process: its pid is alive, its creation time matches and it has not exited.
#[cfg(windows)]
pub fn is_running(process: &TreeProcess) -> bool {
    use windows_tree::{creation_ticks, open, still_active};
    let Some(handle) = open(process.pid) else {
        return false;
    };
    creation_ticks(&handle) == Some(process.created) && still_active(&handle)
}

/// Whether `process` is still running as the same process.
#[cfg(unix)]
pub fn is_running(process: &TreeProcess) -> bool {
    crate::unix_processes::rows()
        .iter()
        .any(|row| row.process == *process)
}

/// The memory a process holds in RAM now, in bytes. None when it cannot be inspected.
#[cfg(windows)]
pub fn working_set(pid: u32) -> Option<u64> {
    windows_tree::working_set(&windows_tree::open(pid)?)
}

/// Outside Windows no process memory is read here.
#[cfg(not(windows))]
pub fn working_set(_pid: u32) -> Option<u64> {
    None
}

/// The full path of a process's program; None when Windows will not say.
#[cfg(windows)]
pub fn process_image(pid: u32) -> Option<std::path::PathBuf> {
    windows_tree::image(&windows_tree::open(pid)?)
}

/// Outside Windows nothing is known about a process's program.
#[cfg(not(windows))]
pub fn process_image(_pid: u32) -> Option<std::path::PathBuf> {
    None
}

/// Whether any process has this pid now. Only Windows saying there is none counts as gone, so a
/// process that may not be opened still counts as running.
#[cfg(windows)]
pub fn process_exists(pid: u32) -> bool {
    windows_tree::exists(pid)
}

/// Whether this user has a process with this pid; one that cannot be asked about counts as running.
#[cfg(target_os = "macos")]
pub fn process_exists(pid: u32) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map_or(true, |status| status.success())
}

/// Elsewhere every process is taken to be running.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn process_exists(_pid: u32) -> bool {
    true
}

#[cfg(windows)]
mod windows_tree {
    use std::mem::size_of;

    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, STILL_ACTIVE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::TreeProcess;

    /// An open kernel handle, closed exactly once when dropped.
    pub(super) struct Handle(HANDLE);

    impl Drop for Handle {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            // SAFETY: the handle came from a successful OpenProcess or CreateToolhelp32Snapshot call and is closed only here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// Opens a process for limited queries. None when the pid has no process or Windows refuses it.
    #[allow(unsafe_code)]
    pub(super) fn open(pid: u32) -> Option<Handle> {
        // SAFETY: OpenProcess takes plain values and returns a new handle that the Handle wrapper owns.
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
            .ok()
            .map(Handle)
    }

    /// The path of an open process's program.
    #[allow(unsafe_code)]
    pub(super) fn image(handle: &Handle) -> Option<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        let mut text = vec![0u16; 32_768];
        let mut length = u32::try_from(text.len()).ok()?;
        // SAFETY: the call writes at most `length` characters into the live buffer and sets `length` to what it wrote.
        unsafe {
            QueryFullProcessImageNameW(
                handle.0,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(text.as_mut_ptr()),
                &mut length,
            )
        }
        .ok()?;
        let length = usize::try_from(length).ok()?;
        Some(std::ffi::OsString::from_wide(text.get(..length)?).into())
    }

    #[allow(unsafe_code)]
    pub(super) fn exists(pid: u32) -> bool {
        use windows::Win32::Foundation::ERROR_INVALID_PARAMETER;
        // SAFETY: OpenProcess takes plain values and returns a new handle that the Handle wrapper owns.
        match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
            Ok(handle) => still_active(&Handle(handle)),
            Err(error) => error.code() != ERROR_INVALID_PARAMETER.to_hresult(),
        }
    }

    /// The creation time of an open process, in FILETIME ticks.
    #[allow(unsafe_code)]
    pub(super) fn creation_ticks(handle: &Handle) -> Option<u64> {
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: GetProcessTimes writes four FILETIME values into the live locals passed by pointer, on an open handle.
        unsafe { GetProcessTimes(handle.0, &mut created, &mut exited, &mut kernel, &mut user) }
            .ok()?;
        Some((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    /// The working set of an open process, in bytes.
    #[allow(unsafe_code)]
    pub(super) fn working_set(handle: &Handle) -> Option<u64> {
        let size = u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: size,
            ..Default::default()
        };
        // SAFETY: the call writes at most `size` bytes into the live local passed by pointer, on an open handle.
        let read = unsafe { K32GetProcessMemoryInfo(handle.0, &mut counters, size) };
        read.as_bool()
            .then(|| u64::try_from(counters.WorkingSetSize).unwrap_or(u64::MAX))
    }

    /// Whether an open process has not exited yet.
    #[allow(unsafe_code)]
    pub(super) fn still_active(handle: &Handle) -> bool {
        let mut code = 0u32;
        // SAFETY: GetExitCodeProcess writes one u32 into the live local passed by pointer, on an open handle.
        let read = unsafe { GetExitCodeProcess(handle.0, &mut code) };
        read.is_ok() && code == STILL_ACTIVE.0 as u32
    }

    /// The pid and creation time of a process, or None when it cannot be inspected.
    pub(super) fn identity(pid: u32) -> Option<TreeProcess> {
        let handle = open(pid)?;
        let created = creation_ticks(&handle)?;
        Some(TreeProcess { pid, created })
    }

    /// Every (pid, parent pid) pair in one process snapshot. Empty when the snapshot cannot be taken.
    #[allow(unsafe_code)]
    pub(super) fn parent_links() -> Vec<(u32, u32)> {
        // SAFETY: the snapshot handle is owned by the Handle wrapper and closed once. PROCESSENTRY32W is written only through
        // the pointer to a live local whose dwSize is set before the first call, as the Toolhelp API requires.
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Handle) else {
                return Vec::new();
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut links = Vec::new();
            if Process32FirstW(snapshot.0, &mut entry).is_err() {
                return links;
            }
            loop {
                links.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snapshot.0, &mut entry).is_err() {
                    return links;
                }
            }
        }
    }

    /// Process entries from one Toolhelp snapshot, with creation times queried through the shared process helpers.
    #[allow(unsafe_code)]
    pub(super) fn process_entries() -> Option<Vec<super::ProcessEntry>> {
        // SAFETY: the snapshot handle is owned by Handle and every Toolhelp write targets a live entry with dwSize set.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                .ok()
                .map(Handle)?;
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot.0, &mut entry).is_err() {
                return Some(Vec::new());
            }
            let mut rows = Vec::new();
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(entry.szExeFile.len());
                let pid = entry.th32ProcessID;
                rows.push(super::ProcessEntry {
                    pid,
                    parent_pid: entry.th32ParentProcessID,
                    created: open(pid).and_then(|handle| creation_ticks(&handle)),
                    image: String::from_utf16_lossy(&entry.szExeFile[..end]),
                });
                if Process32NextW(snapshot.0, &mut entry).is_err() {
                    break;
                }
            }
            Some(rows)
        }
    }

    /// The pids whose parent is `parent`, excluding the process itself.
    pub(super) fn children_of(links: &[(u32, u32)], parent: u32) -> impl Iterator<Item = u32> + '_ {
        links
            .iter()
            .filter(move |(pid, parent_pid)| *parent_pid == parent && *pid != parent)
            .map(|(pid, _)| *pid)
    }
}
