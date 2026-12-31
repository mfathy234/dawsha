//! DPAPI-backed secret storage shared by the native window's tools and workspaces.

use dawsha_db::connection_store::SecretStore as DatabaseSecretStore;
use dawsha_devtools::SecretStore as ToolSecretStore;
use dawsha_http::{MachineCipher, SecretProvider};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(target_os = "macos")]
const PROTECT_SECRET: &str = "The secret could not be protected. Secure storage is unavailable.";
#[cfg(not(target_os = "macos"))]
const PROTECT_SECRET: &str =
    "Windows could not protect this secret. Secure storage is unavailable.";
#[cfg(target_os = "macos")]
const UNLOCK_SECRET: &str = "The saved secret could not be unlocked.";
#[cfg(not(target_os = "macos"))]
const UNLOCK_SECRET: &str = "Windows could not unlock the saved secret.";
#[cfg(target_os = "macos")]
const PROTECT_DATA: &str = "The data could not be protected. Secure storage is unavailable.";
#[cfg(not(target_os = "macos"))]
const PROTECT_DATA: &str = "Windows could not protect this data. Secure storage is unavailable.";
#[cfg(target_os = "macos")]
const UNLOCK_DATA: &str = "The data could not be unlocked.";
#[cfg(not(target_os = "macos"))]
const UNLOCK_DATA: &str = "Windows could not unlock this data.";

/// Stores current-user DPAPI protected blobs under one explicitly supplied folder.
#[derive(Debug, Clone)]
pub struct WindowsSecretStore {
    folder: PathBuf,
}

impl WindowsSecretStore {
    /// Creates a store rooted at `folder`; callers may pass a temporary test directory.
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Lists saved developer tool key names and their algorithm identifiers.
    pub fn list_tool_keys(&self) -> Result<Vec<(String, String)>, String> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err("Saved keys could not be listed.".to_owned()),
        };
        let mut keys = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| "Saved keys could not be listed.".to_owned())?;
            let Some(filename) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Some(encoded) = filename.strip_suffix(".dpapi") else {
                continue;
            };
            let Some(name) = decode_safe_name(encoded) else {
                continue;
            };
            let Some(key_name) = name.strip_prefix("tool:") else {
                continue;
            };
            if let Some(payload) = self.read(&name)? {
                if let Some(algorithm) = payload_algorithm(&payload) {
                    keys.push((key_name.to_owned(), algorithm));
                }
            }
        }
        keys.sort_by_key(|left| left.0.to_lowercase());
        Ok(keys)
    }

    /// Loads one saved developer tool key and its algorithm.
    pub fn load_tool_key(&self, name: &str) -> Result<Option<(String, Vec<u8>)>, String> {
        let Some(payload) = self.read(&format!("tool:{name}"))? else {
            return Ok(None);
        };
        let algorithm_length = payload_algorithm_length(&payload)?;
        let algorithm = std::str::from_utf8(&payload[8..8 + algorithm_length])
            .map_err(|_| "The saved key is damaged and could not be opened.".to_owned())?
            .to_owned();
        let secret_at = 8 + algorithm_length;
        Ok(Some((algorithm, payload[secret_at..].to_vec())))
    }

    fn write(&self, key: &str, clear: &[u8]) -> Result<(), String> {
        let protected = dawsha_winsafe::protect(clear).map_err(|_| PROTECT_SECRET.to_owned())?;
        fs::create_dir_all(&self.folder)
            .map_err(|_| "The secure storage folder could not be created.".to_owned())?;
        let target = self.path(key);
        let temp = self.folder.join(format!(
            ".secret-{}-{}.tmp",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        #[cfg(unix)]
        let written = {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&temp)
                .and_then(|mut file| {
                    file.set_permissions(fs::Permissions::from_mode(0o600))?;
                    file.write_all(&protected)
                })
        };
        #[cfg(not(unix))]
        let written = fs::write(&temp, protected);
        written.map_err(|_| "The secret could not be written to secure storage.".to_owned())?;
        if target.exists() {
            fs::remove_file(&target)
                .map_err(|_| "The saved secret could not be replaced.".to_owned())?;
        }
        fs::rename(&temp, &target).map_err(|_| {
            let _ = fs::remove_file(&temp);
            "The secret could not be saved to secure storage.".to_owned()
        })
    }

    fn read(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let path = self.path(key);
        let protected = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("The saved secret could not be read.".to_owned()),
        };
        dawsha_winsafe::unprotect(&protected)
            .map(Some)
            .map_err(|_| UNLOCK_SECRET.to_owned())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        match fs::remove_file(self.path(key)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("The saved secret could not be removed.".to_owned()),
        }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.folder.join(format!("{}.dpapi", safe_name(key)))
    }
}

impl ToolSecretStore for WindowsSecretStore {
    fn save(&mut self, name: &str, algorithm: &str, secret: &[u8]) -> Result<(), String> {
        let mut payload = Vec::with_capacity(
            algorithm
                .len()
                .saturating_add(secret.len())
                .saturating_add(8),
        );
        let algorithm_length = u64::try_from(algorithm.len())
            .map_err(|_| "The algorithm name is too long to save.".to_owned())?;
        payload.extend_from_slice(&algorithm_length.to_le_bytes());
        payload.extend_from_slice(algorithm.as_bytes());
        payload.extend_from_slice(secret);
        self.write(&format!("tool:{name}"), &payload)
    }

    fn load(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(payload) = self.read(&format!("tool:{name}"))? else {
            return Ok(None);
        };
        if payload.len() < 8 {
            return Err("The saved key is damaged and could not be opened.".to_owned());
        }
        let length_bytes: [u8; 8] = payload[..8]
            .try_into()
            .map_err(|_| "The saved key is damaged and could not be opened.".to_owned())?;
        let algorithm_length = usize::try_from(u64::from_le_bytes(length_bytes))
            .map_err(|_| "The saved key is damaged and could not be opened.".to_owned())?;
        let secret_at = 8usize
            .checked_add(algorithm_length)
            .filter(|at| *at <= payload.len())
            .ok_or_else(|| "The saved key is damaged and could not be opened.".to_owned())?;
        Ok(Some(payload[secret_at..].to_vec()))
    }

    fn delete(&mut self, name: &str) -> Result<(), String> {
        self.remove(&format!("tool:{name}"))
    }
}

impl SecretProvider for WindowsSecretStore {
    fn get(&self, scope: &str, key: &str) -> Result<Option<String>, String> {
        let joined = format!("http:{scope}\0{key}");
        self.read(&joined)?
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| "The saved secret is not readable text.".to_owned())
            })
            .transpose()
    }

    fn set(&self, scope: &str, key: &str, value: &str) -> Result<(), String> {
        self.write(&format!("http:{scope}\0{key}"), value.as_bytes())
    }
}

impl MachineCipher for WindowsSecretStore {
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        dawsha_winsafe::protect(plaintext).map_err(|_| PROTECT_DATA.to_owned())
    }

    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        dawsha_winsafe::unprotect(ciphertext).map_err(|_| UNLOCK_DATA.to_owned())
    }
}

impl DatabaseSecretStore for WindowsSecretStore {
    fn seal(&self, value: &str) -> Result<String, String> {
        let bytes =
            dawsha_winsafe::protect(value.as_bytes()).map_err(|_| PROTECT_SECRET.to_owned())?;
        Ok(hex(&bytes))
    }

    fn open(&self, value: &str) -> Result<String, String> {
        let bytes = unhex(value)?;
        let clear = dawsha_winsafe::unprotect(&bytes).map_err(|_| UNLOCK_SECRET.to_owned())?;
        String::from_utf8(clear).map_err(|_| "The saved secret is not readable text.".to_owned())
    }
}

fn safe_name(value: &str) -> String {
    let mut result = String::with_capacity(value.len().saturating_mul(2));
    for byte in value.as_bytes() {
        result.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
        result.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
    }
    if result.is_empty() {
        "empty".to_owned()
    } else {
        result
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(value: &str) -> Result<Vec<u8>, String> {
    let bytes = value.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err("The saved secret is damaged.".to_owned());
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair =
                std::str::from_utf8(pair).map_err(|_| "The saved secret is damaged.".to_owned())?;
            u8::from_str_radix(pair, 16).map_err(|_| "The saved secret is damaged.".to_owned())
        })
        .collect()
}

fn decode_safe_name(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let decoded = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        })
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(decoded).ok()
}

fn payload_algorithm_length(payload: &[u8]) -> Result<usize, String> {
    if payload.len() < 8 {
        return Err("The saved key is damaged and could not be opened.".to_owned());
    }
    let bytes: [u8; 8] = payload[..8]
        .try_into()
        .map_err(|_| "The saved key is damaged and could not be opened.".to_owned())?;
    let length = usize::try_from(u64::from_le_bytes(bytes))
        .map_err(|_| "The saved key is damaged and could not be opened.".to_owned())?;
    if 8usize
        .checked_add(length)
        .is_none_or(|at| at > payload.len())
    {
        return Err("The saved key is damaged and could not be opened.".to_owned());
    }
    Ok(length)
}

fn payload_algorithm(payload: &[u8]) -> Option<String> {
    let length = payload_algorithm_length(payload).ok()?;
    std::str::from_utf8(&payload[8..8 + length])
        .ok()
        .map(str::to_owned)
}
