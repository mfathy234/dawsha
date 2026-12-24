//! Device pairing, hashed token authorization and remote capability checks.

use dawsha_devtools::SecretStore as ProtectedSecretStore;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

const PAIRING_TTL_MS: u64 = 5 * 60 * 1000;
const MAX_PAIRING_ATTEMPTS: u8 = 5;
const TOKEN_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// Secure secret interface used to store only device token digests.
pub trait SecretStore: ProtectedSecretStore + Send {}
impl<T: ProtectedSecretStore + Send> SecretStore for T {}

/// Remote permissions, disabled for new installations and devices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Allows command prompts to be approved or denied.
    pub commands: bool,
    /// Allows questions and plan prompts to be answered.
    pub answers: bool,
    /// Allows messages and terminal input.
    pub messages: bool,
    /// Allows remote session start and stop.
    pub sessions: bool,
    /// Allows full terminal output streaming.
    pub full_output: bool,
}

/// The phone permissions shared by the window and the server. A change takes effect at once and
/// wakes every open socket, also before the server has started.
#[derive(Clone)]
pub struct Permissions {
    current: Arc<Mutex<Capabilities>>,
    changed: Arc<watch::Sender<u64>>,
}

impl Default for Permissions {
    fn default() -> Self {
        Self {
            current: Arc::default(),
            changed: Arc::new(watch::Sender::new(0)),
        }
    }
}

impl Permissions {
    /// The permissions in force; everything is off when they cannot be read.
    pub fn get(&self) -> Capabilities {
        self.current
            .lock()
            .map(|current| *current)
            .unwrap_or_default()
    }

    /// Replaces the permissions.
    pub fn set(&self, capabilities: Capabilities) {
        match self.current.lock() {
            Ok(mut current) => *current = capabilities,
            Err(poisoned) => *poisoned.into_inner() = capabilities,
        }
        self.bump();
    }

    fn bump(&self) {
        self.changed
            .send_modify(|version| *version = version.wrapping_add(1));
    }
}

/// Public paired-device information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Random 128 bit device identifier, encoded as lowercase hexadecimal.
    pub id: String,
    /// Sanitized device label shown in the desktop settings.
    pub name: String,
    /// Pairing time in Unix milliseconds.
    pub paired_at: u64,
    /// Most recent authorization time in Unix milliseconds.
    pub last_seen_at: u64,
}

/// One-time code and its Unix millisecond expiry.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode {
    /// Six decimal digits shown in the pairing dialog and QR link.
    pub code: String,
    /// Code expiry in Unix milliseconds.
    pub expires_at: u64,
}

impl std::fmt::Debug for PairingCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairingCode")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// Persistence for non-secret paired-device metadata.
pub trait DeviceRepository: Send + Sync {
    /// Loads stored device labels and timestamps.
    fn load(&self) -> Result<Vec<Device>, String>;
    /// Replaces stored device labels and timestamps.
    fn save(&self, devices: &[Device]) -> Result<(), String>;
}

#[derive(Clone)]
struct StoredDevice {
    device: Device,
    digest: [u8; 32],
}

struct State {
    devices: Vec<StoredDevice>,
    code: Option<ActiveCode>,
}

struct ActiveCode {
    code: String,
    expires_at: u64,
    attempts: u8,
}

/// Pairing and authorization service. Clones share revocation and permission state.
#[derive(Clone)]
pub struct RemoteAuth {
    state: Arc<Mutex<State>>,
    secrets: Arc<Mutex<Box<dyn SecretStore>>>,
    repository: Arc<dyn DeviceRepository>,
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
    permissions: Permissions,
}

/// A newly paired device and its one-time raw token.
#[derive(Clone, PartialEq, Eq)]
pub struct PairedDevice {
    /// Public device metadata.
    pub device: Device,
    /// Secret token returned once to the pairing browser.
    pub token: String,
}

impl std::fmt::Debug for PairedDevice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PairedDevice")
            .field("device", &self.device)
            .finish_non_exhaustive()
    }
}

impl RemoteAuth {
    /// Loads paired-device metadata and their digests from protected storage.
    pub fn new(
        secrets: Box<dyn SecretStore>,
        repository: Arc<dyn DeviceRepository>,
        now: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let mut stored = Vec::new();
        for device in repository.load()? {
            if !valid_device_id(&device.id) {
                continue;
            }
            // A device whose digest is missing or damaged is dropped; the others stay paired.
            let digest = secrets
                .load(&secret_key(&device.id))
                .ok()
                .flatten()
                .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok());
            let Some(digest) = digest else {
                continue;
            };
            stored.push(StoredDevice { device, digest });
        }
        Ok(Self {
            state: Arc::new(Mutex::new(State {
                devices: stored,
                code: None,
            })),
            secrets: Arc::new(Mutex::new(secrets)),
            repository,
            now: Arc::new(now),
            permissions: Permissions::default(),
        })
    }

    /// Reads the phone permissions from a handle the window also writes to.
    pub fn with_permissions(mut self, permissions: Permissions) -> Self {
        self.permissions = permissions;
        self
    }

    /// Signals revocations, expiries and permission changes.
    pub(crate) fn changes(&self) -> watch::Receiver<u64> {
        self.permissions.changed.subscribe()
    }

    /// Creates a cryptographically random six digit pairing code valid for five minutes.
    pub fn create_pairing_code(&self) -> Result<PairingCode, String> {
        let code = random_decimal_code()?;
        let expires_at = (self.now)().saturating_add(PAIRING_TTL_MS);
        let mut state = self.lock_state()?;
        state.code = Some(ActiveCode {
            code: code.clone(),
            expires_at,
            attempts: 0,
        });
        Ok(PairingCode { code, expires_at })
    }

    /// Consumes the active code and returns a token only once.
    pub fn pair(&self, code: &str, name: &str) -> Result<PairedDevice, String> {
        let now = (self.now)();
        let mut state = self.lock_state()?;
        let active = state.code.as_mut().ok_or_else(invalid_code)?;
        if now >= active.expires_at || active.attempts >= MAX_PAIRING_ATTEMPTS {
            state.code = None;
            return Err(invalid_code());
        }
        active.attempts = active.attempts.saturating_add(1);
        let valid = constant_time_code_match(code, &active.code);
        if !valid {
            if active.attempts >= MAX_PAIRING_ATTEMPTS {
                state.code = None;
            }
            return Err(invalid_code());
        }
        state.code = None;
        let id = random_hex(16)?;
        let token = random_hex(32)?;
        let digest = digest(token.as_bytes());
        let safe_name = sanitize_name(name);
        let device = Device {
            id: id.clone(),
            name: safe_name,
            paired_at: now,
            last_seen_at: now,
        };
        {
            let mut secrets = self
                .secrets
                .lock()
                .map_err(|_| "Secure storage is unavailable.".to_owned())?;
            secrets
                .save(&secret_key(&id), "sha256", &digest)
                .map_err(|_| "The paired device could not be saved securely.".to_owned())?;
        }
        state.devices.push(StoredDevice {
            device: device.clone(),
            digest,
        });
        if let Err(error) = self.repository.save(&public_devices(&state.devices)) {
            state.devices.pop();
            if let Ok(mut secrets) = self.secrets.lock() {
                let _ = secrets.delete(&secret_key(&id));
            }
            return Err(error);
        }
        Ok(PairedDevice { device, token })
    }

    /// Checks a token using a constant-time digest comparison and updates last-seen metadata.
    pub fn authorize(&self, token: &str) -> Option<Device> {
        if token.len() < 32 || token.len() > 128 {
            return None;
        }
        let now = (self.now)();
        let mut state = self.state.lock().ok()?;
        let digest = digest(token.as_bytes());
        let index = state
            .devices
            .iter()
            .position(|candidate| constant_time_equal(&candidate.digest, &digest))?;
        let device = &state.devices[index].device;
        if now >= device.paired_at.saturating_add(TOKEN_TTL_MS) {
            let expired = state.devices.remove(index);
            let _ = self.repository.save(&public_devices(&state.devices));
            if let Ok(mut secrets) = self.secrets.lock() {
                let _ = secrets.delete(&secret_key(&expired.device.id));
            }
            self.permissions.bump();
            return None;
        }
        state.devices[index].device.last_seen_at = now;
        Some(state.devices[index].device.clone())
    }

    /// Returns true when the authorized device has the requested permission.
    pub fn can(&self, token: &str, permission: &str) -> bool {
        if self.authorize(token).is_none() {
            return false;
        }
        if permission == "read" {
            return true;
        }
        let capabilities = self.permissions.get();
        match permission {
            "commands" => capabilities.commands,
            "answers" => capabilities.answers,
            "approvals" => capabilities.commands || capabilities.answers,
            "messages" => capabilities.messages,
            "sessions" => capabilities.sessions,
            "fullOutput" => capabilities.full_output,
            _ => false,
        }
    }

    /// Replaces remote capabilities.
    pub fn set_capabilities(&self, capabilities: Capabilities) -> Result<(), String> {
        self.permissions.set(capabilities);
        Ok(())
    }

    /// Returns the current permissions for paired devices.
    pub fn capabilities(&self) -> Result<Capabilities, String> {
        Ok(self.permissions.get())
    }

    /// Lists paired devices without returning token material.
    pub fn list_devices(&self) -> Result<Vec<Device>, String> {
        Ok(public_devices(&self.lock_state()?.devices))
    }

    /// Revokes a paired device and deletes its protected token digest.
    pub fn revoke(&self, id: &str) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        let Some(index) = state
            .devices
            .iter()
            .position(|device| device.device.id == id)
        else {
            return false;
        };
        let removed = state.devices.remove(index);
        if self
            .repository
            .save(&public_devices(&state.devices))
            .is_err()
        {
            state.devices.insert(index, removed);
            return false;
        }
        if let Ok(mut secrets) = self.secrets.lock() {
            let _ = secrets.delete(&secret_key(id));
        }
        self.permissions.bump();
        true
    }

    fn lock_state(&self) -> Result<std::sync::MutexGuard<'_, State>, String> {
        self.state
            .lock()
            .map_err(|_| "Remote authorization is unavailable.".to_owned())
    }
}

fn invalid_code() -> String {
    "That pairing code is invalid or expired.".to_owned()
}

fn secret_key(id: &str) -> String {
    format!("remote-device:{id}")
}

fn digest(token: &[u8]) -> [u8; 32] {
    Sha256::digest(token).into()
}

fn constant_time_equal(left: &[u8; 32], right: &[u8; 32]) -> bool {
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

fn constant_time_code_match(submitted: &str, expected: &str) -> bool {
    let mut candidate = [0_u8; 6];
    let bytes = submitted.as_bytes();
    for (index, byte) in candidate.iter_mut().enumerate() {
        *byte = bytes.get(index).copied().unwrap_or(0);
    }
    let target = expected.as_bytes();
    let mut difference =
        u8::from(submitted.len() != 6 || !submitted.bytes().all(|byte| byte.is_ascii_digit()));
    for (left, right) in candidate.iter().zip(target) {
        difference |= left ^ right;
    }
    difference == 0
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    let trimmed = cleaned.trim();
    let short: String = trimmed.chars().take(40).collect();
    if short.is_empty() {
        "Browser".to_owned()
    } else {
        short
    }
}

fn public_devices(devices: &[StoredDevice]) -> Vec<Device> {
    devices.iter().map(|stored| stored.device.clone()).collect()
}

fn valid_device_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn random_hex(length: usize) -> Result<String, String> {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).map_err(|_| "Secure random values are unavailable.".to_owned())?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(length.saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        output.push(char::from(HEX[high]));
        output.push(char::from(HEX[low]));
    }
    Ok(output)
}

fn random_decimal_code() -> Result<String, String> {
    let mut bytes = [0_u8; 4];
    getrandom::fill(&mut bytes).map_err(|_| "Secure random values are unavailable.".to_owned())?;
    let number = u32::from_ne_bytes(bytes) % 900_000 + 100_000;
    Ok(number.to_string())
}
