use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

const MAGIC: &[u8] = b"DWSHMAC1";
const SERVICE: &str = "io.github.mfathy234.dawsha.native";
const ACCOUNT: &str = "master-key";
static KEY: OnceLock<Mutex<Option<[u8; 32]>>> = OnceLock::new();

enum AddError {
    Duplicate,
    Failed,
}

trait Keychain {
    fn read(&self) -> Result<Option<[u8; 32]>, String>;
    fn add(&self, key: &[u8; 32]) -> Result<(), AddError>;
}

struct Security {
    path: String,
}

impl Security {
    fn login() -> Result<Self, String> {
        let output = Command::new("/usr/bin/security")
            .arg("login-keychain")
            .output()
            .map_err(|_| "The login keychain could not be found.".to_string())?;
        if !output.status.success() {
            return Err("The login keychain could not be found.".into());
        }
        let path = std::str::from_utf8(&output.stdout)
            .map_err(|_| "The login keychain path is invalid.".to_string())?
            .trim();
        let path = path
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .ok_or_else(|| "The login keychain path is invalid.".to_string())?;
        if path.is_empty() || path.contains(['\n', '\r', '"', '\\']) {
            return Err("The login keychain path is invalid.".into());
        }
        Ok(Self {
            path: path.to_string(),
        })
    }
}

impl Keychain for Security {
    fn read(&self) -> Result<Option<[u8; 32]>, String> {
        let output = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"])
            .arg(&self.path)
            .output()
            .map_err(|_| "The login keychain could not be accessed.".to_string())?;
        if output.status.code() == Some(44) {
            return Ok(None);
        }
        if !output.status.success() {
            return Err("The login keychain could not be accessed.".into());
        }
        let encoded = std::str::from_utf8(&output.stdout)
            .map_err(|_| "The saved master key is invalid.".to_string())?;
        let key = STANDARD
            .decode(encoded.trim())
            .map_err(|_| "The saved master key is invalid.".to_string())?;
        Ok(Some(key.try_into().map_err(|_| {
            "The saved master key is invalid.".to_string()
        })?))
    }

    fn add(&self, key: &[u8; 32]) -> Result<(), AddError> {
        let mut child = Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| AddError::Failed)?;
        let command = format!(
            "add-generic-password -s {SERVICE} -a {ACCOUNT} -w {} \"{}\"\n",
            STANDARD.encode(key),
            self.path
        );
        let sent = child
            .stdin
            .take()
            .ok_or(AddError::Failed)?
            .write_all(command.as_bytes());
        let output = child.wait_with_output().map_err(|_| AddError::Failed)?;
        sent.map_err(|_| AddError::Failed)?;
        if output.status.success() {
            return Ok(());
        }
        if String::from_utf8_lossy(&output.stderr).contains("already exists") {
            return Err(AddError::Duplicate);
        }
        Err(AddError::Failed)
    }
}

fn load_key(store: &impl Keychain) -> Result<[u8; 32], String> {
    if let Some(key) = store.read()? {
        return Ok(key);
    }
    let mut key = [0; 32];
    getrandom::getrandom(&mut key)
        .map_err(|_| "A master key could not be generated.".to_string())?;
    match store.add(&key) {
        Ok(()) => match store.read()? {
            Some(saved) if saved == key => Ok(key),
            _ => Err("The saved master key could not be verified.".into()),
        },
        Err(AddError::Duplicate) => store
            .read()?
            .ok_or_else(|| "The saved master key could not be read.".into()),
        Err(AddError::Failed) => {
            Err("The master key could not be saved to the login keychain.".into())
        }
    }
}

fn key() -> Result<[u8; 32], String> {
    let mut cached = KEY
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| "The master key could not be accessed.".to_string())?;
    if let Some(key) = *cached {
        return Ok(key);
    }
    let key = load_key(&Security::login()?)?;
    *cached = Some(key);
    Ok(key)
}

fn encrypt(key: &[u8; 32], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce = [0; 12];
    getrandom::getrandom(&mut nonce)
        .map_err(|_| "A secure nonce could not be generated.".to_string())?;
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|_| "The master key is invalid.".to_string())?;
    let encrypted = cipher
        .encrypt(Nonce::from_slice(&nonce), input)
        .map_err(|_| "The data could not be encrypted.".to_string())?;
    let mut record = Vec::with_capacity(MAGIC.len() + nonce.len() + encrypted.len());
    record.extend_from_slice(MAGIC);
    record.extend_from_slice(&nonce);
    record.extend_from_slice(&encrypted);
    Ok(record)
}

fn decrypt(key: &[u8; 32], input: &[u8]) -> Result<Vec<u8>, String> {
    let body = input
        .strip_prefix(MAGIC)
        .ok_or_else(|| "The saved data has an unsupported encryption format.".to_string())?;
    if body.len() < 12 + 16 {
        return Err("The saved encrypted data is incomplete.".into());
    }
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|_| "The master key is invalid.".to_string())?;
    cipher
        .decrypt(Nonce::from_slice(&body[..12]), &body[12..])
        .map_err(|_| "The saved data could not be authenticated.".to_string())
}

pub(super) fn protect(input: &[u8]) -> Result<Vec<u8>, String> {
    encrypt(&key()?, input)
}
pub(super) fn unprotect(input: &[u8]) -> Result<Vec<u8>, String> {
    if !input.starts_with(MAGIC) {
        return Err("The saved data has an unsupported encryption format.".into());
    }
    if input.len() < MAGIC.len() + 12 + 16 {
        return Err("The saved encrypted data is incomplete.".into());
    }
    decrypt(&key()?, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Fake {
        key: RefCell<Option<[u8; 32]>>,
        reads_fail: bool,
        race: bool,
        adds: Cell<usize>,
    }

    impl Keychain for Fake {
        fn read(&self) -> Result<Option<[u8; 32]>, String> {
            if self.reads_fail {
                return Err("Keychain is locked.".into());
            }
            Ok(*self.key.borrow())
        }
        fn add(&self, key: &[u8; 32]) -> Result<(), AddError> {
            self.adds.set(self.adds.get() + 1);
            if self.race {
                *self.key.borrow_mut() = Some([7; 32]);
                return Err(AddError::Duplicate);
            }
            *self.key.borrow_mut() = Some(*key);
            Ok(())
        }
    }

    fn fake(reads_fail: bool, race: bool) -> Fake {
        Fake {
            key: RefCell::new(None),
            reads_fail,
            race,
            adds: Cell::new(0),
        }
    }

    #[test]
    fn encryption_round_trip_and_rejects_bad_records() {
        let key = [3; 32];
        let record = encrypt(&key, b"test").unwrap();
        assert_eq!(decrypt(&key, &record).unwrap(), b"test");
        assert_ne!(record, encrypt(&key, b"test").unwrap());
        let mut tampered = record.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(decrypt(&key, &tampered).is_err());
        let mut wrong_magic = record.clone();
        wrong_magic[0] ^= 1;
        assert!(decrypt(&key, &wrong_magic).is_err());
        assert!(decrypt(&key, &record[..record.len() - 16]).is_err());
        assert!(unprotect(b"wrong magic").is_err());
        assert!(unprotect(MAGIC).is_err());
    }

    #[test]
    fn missing_key_is_created_only_once() {
        let store = fake(false, false);
        let first = load_key(&store).unwrap();
        assert_eq!(first, load_key(&store).unwrap());
        assert_eq!(store.adds.get(), 1);
    }

    #[test]
    fn failure_never_creates_key() {
        let store = fake(true, false);
        assert!(load_key(&store).is_err());
        assert_eq!(store.adds.get(), 0);
    }

    #[test]
    fn racing_creation_uses_existing_key() {
        let store = fake(false, true);
        assert_eq!(load_key(&store).unwrap(), [7; 32]);
        assert_eq!(store.adds.get(), 1);
    }
}
