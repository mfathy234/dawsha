//! Where a local socket lives. On a Mac every user can write in the shared socket folder, so Dawsha's sockets are kept
//! in a folder there that only this user can open: nobody else can put a socket of their own in its place.

use std::io;

/// The socket's name as the system takes it. Fails when its folder could belong to someone else.
#[cfg(not(target_os = "macos"))]
pub fn private(name: &str) -> io::Result<String> {
    Ok(name.to_string())
}

/// The socket's name as the system takes it. Fails when its folder could belong to someone else.
#[cfg(target_os = "macos")]
pub fn private(name: &str) -> io::Result<String> {
    if name.is_empty() || name.contains('/') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid socket name",
        ));
    }
    let uid = crate::local_socket::uid()?;
    let folder = format!("dawsha-{uid}");
    claim(&std::path::Path::new(ROOT).join(&folder), uid)?;
    Ok(format!("{folder}/{name}"))
}

/// The folder the system puts named sockets in.
#[cfg(target_os = "macos")]
pub const ROOT: &str = "/tmp";

/// Makes the folder, or checks that the one there is this user's own and closed to everyone else.
#[cfg(target_os = "macos")]
fn claim(folder: &std::path::Path, uid: u32) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let found = std::fs::symlink_metadata(folder)?;
    if found.is_dir() && found.uid() == uid && found.mode() & 0o077 == 0 {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe socket folder",
        ))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn only_a_closed_folder_of_this_user_is_used() {
        let uid = crate::local_socket::uid().unwrap();
        let root = std::env::temp_dir().join(format!("dawsha-claim-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let folder = root.join("own");
        claim(&folder, uid).unwrap();
        claim(&folder, uid).unwrap();
        assert!(claim(&folder, uid + 1).is_err(), "someone else's folder");
        let link = root.join("link");
        symlink(&folder, &link).unwrap();
        assert!(claim(&link, uid).is_err(), "a link");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(claim(&folder, uid).is_err(), "an open folder");
        std::fs::remove_dir_all(root).unwrap();
        assert!(private("../x").is_err());
    }
}
