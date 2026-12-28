//! The free and whole space of the disk a folder is on.

/// `(free for this person, whole)` in bytes. None when Windows cannot say.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn disk_space(folder: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut whole) = (0_u64, 0_u64);
    // SAFETY: the name ends in NUL and outlives the call, which writes two live locals.
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(name.as_ptr()),
            Some(&mut free),
            Some(&mut whole),
            None,
        )
    }
    .ok()?;
    Some((free, whole))
}

/// Outside Windows no disk is asked.
#[cfg(not(windows))]
pub fn disk_space(_folder: &std::path::Path) -> Option<(u64, u64)> {
    None
}
