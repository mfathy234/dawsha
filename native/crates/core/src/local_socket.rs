//! Safe recovery of a local socket left by a stopped process.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::OnceLock;

static UID: OnceLock<u32> = OnceLock::new();

/// This user's id, read from a file the process makes.
pub(crate) fn uid() -> io::Result<u32> {
    if let Some(uid) = UID.get() {
        return Ok(*uid);
    }
    let identity = std::env::temp_dir().join(format!(
        "dawsha-uid-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&identity)?;
    let uid = file.metadata()?.uid();
    fs::remove_file(identity)?;
    Ok(*UID.get_or_init(|| uid))
}

/// Creates a listener without displacing a live listener.
pub fn listen<T>(socket: &Path, lock: &Path, create: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let uid = uid()?;
    let guard = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(lock)?;
    let meta = guard.metadata()?;
    let named = fs::symlink_metadata(lock)?;
    if !named.is_file()
        || named.uid() != uid
        || meta.ino() != named.ino()
        || meta.dev() != named.dev()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe socket lock",
        ));
    }
    guard.lock()?;
    match create() {
        Ok(listener) => Ok(listener),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            if !matches!(UnixStream::connect(socket), Err(ref failure) if failure.kind() == io::ErrorKind::ConnectionRefused)
            {
                return Err(error);
            }
            let metadata = fs::symlink_metadata(socket)?;
            if !metadata.file_type().is_socket() || metadata.uid() != uid {
                return Err(error);
            }
            fs::remove_file(socket)?;
            create()
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn stale_socket_is_recovered_but_live_socket_is_kept() {
        let folder =
            std::env::temp_dir().join(format!("dawsha-socket-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("test.sock");
        let lock = folder.join("test.lock");
        let live = UnixListener::bind(&socket).unwrap();
        assert_eq!(
            listen(&socket, &lock, || UnixListener::bind(&socket))
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AddrInUse
        );
        drop(live);
        let recovered = listen(&socket, &lock, || UnixListener::bind(&socket)).unwrap();
        drop(recovered);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn simultaneous_starters_do_not_displace_each_other() {
        let folder =
            std::env::temp_dir().join(format!("dawsha-socket-race-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("test.sock");
        let lock = folder.join("test.lock");
        drop(UnixListener::bind(&socket).unwrap());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let (send, receive) = std::sync::mpsc::channel();
        for _ in 0..2 {
            let (socket, lock, barrier, send) =
                (socket.clone(), lock.clone(), barrier.clone(), send.clone());
            std::thread::spawn(move || {
                barrier.wait();
                send.send(listen(&socket, &lock, || UnixListener::bind(&socket)))
                    .unwrap();
            });
        }
        barrier.wait();
        let results = [receive.recv().unwrap(), receive.recv().unwrap()];
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(results.iter().filter(|result| matches!(result, Err(error) if error.kind() == io::ErrorKind::AddrInUse)).count(), 1);
        drop(results);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
