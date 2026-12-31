//! The free and whole space of the disk a folder is on.

/// `(free for this person, whole)` in bytes. None when the system cannot say.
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

/// `(free for this person, whole)` in bytes. None when the system cannot say.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn disk_space(folder: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut disk = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // SAFETY: the name ends in NUL and outlives the call, which writes one live local.
    if unsafe { libc::statfs(name.as_ptr(), disk.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: the call succeeded, and every bit pattern of this plain C struct is a value.
    let disk = unsafe { disk.assume_init() };
    let block = u64::from(disk.f_bsize);
    Some((
        disk.f_bavail.checked_mul(block)?,
        disk.f_blocks.checked_mul(block)?,
    ))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::disk_space;
    use std::path::Path;

    #[test]
    fn a_folder_tells_its_disk_and_a_missing_one_does_not() {
        let (free, whole) = disk_space(&std::env::temp_dir()).expect("the disk answers");
        assert!(free > 0 && free < whole);
        let missing = Path::new("/no-such-folder-for-dawsha");
        assert_eq!(disk_space(missing), None);
    }
}

/// On other systems no disk is asked.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn disk_space(_folder: &std::path::Path) -> Option<(u64, u64)> {
    None
}
