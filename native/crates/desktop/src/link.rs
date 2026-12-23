//! The window's connection to the supervisor: starts it when needed and moves messages on threads.

use dawsha_core::conn::Conn;
use dawsha_core::message::Message;
use dawsha_supervisor::paths::{pipe_name, read_credential};
use dawsha_supervisor::server::Half;
use std::io;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A live connection: messages arrive on `inbox`, `send` writes to the supervisor.
pub struct Link {
    /// Messages from the supervisor, read on a background thread.
    pub inbox: Receiver<Message>,
    writer: Arc<Mutex<Conn<io::Empty, Half>>>,
    /// The generation the supervisor gave this window.
    pub generation: u64,
    /// True when this window started the supervisor, so it runs this window's build; an older supervisor may still be running.
    pub started_by_window: bool,
    /// Whether the connected supervisor accepted the current protocol.
    pub current_protocol: bool,
}

impl Link {
    /// Connects, starting `dawsha-supervisor.exe` from this program's folder if none is running.
    pub fn open() -> io::Result<Self> {
        let name = pipe_name();
        if let Some(link) = Self::try_connect(&name)? {
            return Ok(link);
        }
        start_supervisor()?;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Some(mut link) = Self::try_connect(&name)? {
                link.started_by_window = true;
                return Ok(link);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the session supervisor did not start",
        ))
    }

    fn try_connect(name: &str) -> io::Result<Option<Self>> {
        let Ok(credential) = read_credential() else {
            return Ok(None);
        };
        let (connection, current_protocol) = match negotiate(|version| {
            dawsha_supervisor::server::connect_version(name, credential.clone(), version)
        }) {
            Ok(result) => result,
            // A supervisor that has just started may have saved its key after this one was read.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                return match read_credential() {
                    Ok(now) if now != credential => Ok(None),
                    _ => Err(error),
                }
            }
            Err(_) => return Ok(None),
        };
        let (mut reader, writer, generation) = connection;
        let (tx, inbox) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(Some(message)) = reader.recv() {
                if tx.send(message).is_err() {
                    return;
                }
                crate::wake::now();
            }
        });
        Ok(Some(Self {
            inbox,
            writer: Arc::new(Mutex::new(writer)),
            generation,
            started_by_window: false,
            current_protocol,
        }))
    }

    /// Sends one message; returns false when the connection is gone.
    pub fn send(&self, message: &Message) -> bool {
        self.writer
            .lock()
            .map(|mut w| w.send(message).is_ok())
            .unwrap_or(false)
    }
}

fn negotiate<T>(mut connect: impl FnMut(u16) -> io::Result<T>) -> io::Result<(T, bool)> {
    match connect(dawsha_supervisor::server::PROTOCOL) {
        Ok(value) => Ok((value, true)),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            connect(1).map(|value| (value, false))
        }
        Err(error) => Err(error),
    }
}

fn start_supervisor() -> io::Result<()> {
    let exe = std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "dawsha-supervisor.exe"
    } else {
        "dawsha-supervisor"
    });
    let mut cmd = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::negotiate;
    use dawsha_core::handshake::Credential;
    use std::io;
    use std::time::{Duration, Instant};

    #[test]
    fn v1_only_supervisor_is_retried_and_disables_current_protocol_features() {
        let name = format!("dawsha-native-v1-{}", std::process::id());
        let credential = Credential([31; 32]);
        let server_name = name.clone();
        let server_credential = credential.clone();
        std::thread::spawn(move || {
            dawsha_supervisor::server::serve_with_protocol(
                &server_name,
                server_credential,
                Duration::from_secs(30),
                1,
            )
        });
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if dawsha_supervisor::server::connect_version(&name, credential.clone(), 1).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let (_, current) = negotiate(|version| {
            dawsha_supervisor::server::connect_version(&name, credential.clone(), version)
        })
        .expect("v1 supervisor should connect after refusing v2");
        assert!(!current);
    }

    #[test]
    fn a_credential_refusal_is_not_reported_as_a_version_problem() {
        let mut attempts = Vec::new();
        let result = negotiate::<()>(|version| {
            attempts.push(version);
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused"))
        });
        let error = result.expect_err("bad credentials should remain refused");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(error.to_string(), "refused");
        assert_eq!(attempts, vec![2, 1]);
    }
}
