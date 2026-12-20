//! DevOps access tokens on disk, encrypted with the same secure storage as saved logins.

use dawsha_accounts::cipher::Cipher;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const READ_FAILED: &str = "The saved DevOps token could not be read.";
const WRITE_FAILED: &str = "The DevOps token could not be saved.";

/// The file that holds the token for one provider and host: the SHA-256 of "kind:host" in hex.
pub fn token_path(folder: &Path, kind: &str, host: &str) -> PathBuf {
    let digest = Sha256::digest(format!("{kind}:{host}").as_bytes());
    let name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    folder.join(name)
}

/// Saves, reads and removes encrypted DevOps tokens in one folder.
pub struct DevopsTokens<'a, C: Cipher> {
    folder: PathBuf,
    cipher: &'a C,
}

impl<'a, C: Cipher> DevopsTokens<'a, C> {
    /// Keeps tokens in `folder`, encrypted with `cipher`.
    pub fn new(folder: PathBuf, cipher: &'a C) -> Self {
        Self { folder, cipher }
    }

    /// The saved token for a provider and host, or None when there is none.
    pub fn get(&self, kind: &str, host: &str) -> Result<Option<String>, String> {
        let bytes = match fs::read(token_path(&self.folder, kind, host)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(READ_FAILED.into()),
        };
        let plain = self
            .cipher
            .decrypt(&bytes)
            .map_err(|_| READ_FAILED.to_owned())?;
        String::from_utf8(plain)
            .map(Some)
            .map_err(|_| READ_FAILED.to_owned())
    }

    /// Saves a token. It is written to a temporary file and renamed into place.
    pub fn set(&self, kind: &str, host: &str, token: &str) -> Result<(), String> {
        let encrypted = self
            .cipher
            .encrypt(token.as_bytes())
            .map_err(|_| WRITE_FAILED.to_owned())?;
        fs::create_dir_all(&self.folder).map_err(|_| WRITE_FAILED.to_owned())?;
        let path = token_path(&self.folder, kind, host);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let temp = PathBuf::from(format!(
            "{}.{}.{nanos}.tmp",
            path.display(),
            std::process::id()
        ));
        let result = fs::write(&temp, &encrypted).and_then(|()| fs::rename(&temp, &path));
        let _ = fs::remove_file(&temp);
        result.map_err(|_| WRITE_FAILED.to_owned())
    }

    /// Removes the saved token for a provider and host. A missing token is not an error.
    pub fn remove(&self, kind: &str, host: &str) -> Result<(), String> {
        match fs::remove_file(token_path(&self.folder, kind, host)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(_) => Err(WRITE_FAILED.into()),
        }
    }
}
