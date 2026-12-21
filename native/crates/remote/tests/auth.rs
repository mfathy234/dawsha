//! Electron-compatible pairing, token lifetime and permission tests.

use dawsha_remote::{Capabilities, Device, DeviceRepository, RemoteAuth};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MemorySecrets(Mutex<BTreeMap<String, Vec<u8>>>);

impl dawsha_devtools::SecretStore for MemorySecrets {
    fn save(&mut self, name: &str, algorithm: &str, secret: &[u8]) -> Result<(), String> {
        if algorithm != "sha256" {
            return Err("unsupported algorithm".to_owned());
        }
        self.0
            .lock()
            .map_err(|_| "locked".to_owned())?
            .insert(name.to_owned(), secret.to_vec());
        Ok(())
    }

    fn load(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "locked".to_owned())?
            .get(name)
            .cloned())
    }

    fn delete(&mut self, name: &str) -> Result<(), String> {
        self.0.lock().map_err(|_| "locked".to_owned())?.remove(name);
        Ok(())
    }
}

#[derive(Default)]
struct MemoryDevices(Mutex<Vec<Device>>);

impl DeviceRepository for MemoryDevices {
    fn load(&self) -> Result<Vec<Device>, String> {
        Ok(self.0.lock().map_err(|_| "locked".to_owned())?.clone())
    }

    fn save(&self, devices: &[Device]) -> Result<(), String> {
        *self.0.lock().map_err(|_| "locked".to_owned())? = devices.to_vec();
        Ok(())
    }
}

fn create_auth(
    secrets: &Arc<Mutex<MemorySecrets>>,
    devices: &Arc<MemoryDevices>,
    now: impl Fn() -> u64 + Send + Sync + 'static,
) -> RemoteAuth {
    let store = Arc::clone(secrets);
    RemoteAuth::new(Box::new(SharedSecrets(store)), devices.clone(), now).expect("auth loads")
}

struct SharedSecrets(Arc<Mutex<MemorySecrets>>);

impl dawsha_devtools::SecretStore for SharedSecrets {
    fn save(&mut self, name: &str, algorithm: &str, secret: &[u8]) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "locked".to_owned())?
            .save(name, algorithm, secret)
    }

    fn load(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.0.lock().map_err(|_| "locked".to_owned())?.load(name)
    }

    fn delete(&mut self, name: &str) -> Result<(), String> {
        self.0.lock().map_err(|_| "locked".to_owned())?.delete(name)
    }
}

#[test]
fn pairs_once_and_stores_only_a_digest_with_arabic_device_name() {
    let secrets = Arc::new(Mutex::new(MemorySecrets::default()));
    let auth = create_auth(&secrets, &Arc::new(MemoryDevices::default()), || 1_000);
    let code = auth.create_pairing_code().expect("pairing code");
    assert_eq!(code.expires_at, 301_000);

    let paired = auth.pair(&code.code, "هاتف العمل").expect("valid pairing");
    assert_eq!(paired.device.name, "هاتف العمل");
    let stored = secrets.lock().expect("unlocked");
    let values = stored.0.lock().expect("unlocked");
    assert!(!values.values().any(|value| value
        .windows(paired.token.len())
        .any(|part| part == paired.token.as_bytes())));
    assert!(auth.pair(&code.code, "Second").is_err());
    assert_eq!(
        auth.authorize(&paired.token).expect("authorized").name,
        "هاتف العمل"
    );
}

#[test]
fn expires_codes_limits_attempts_and_expires_tokens() {
    let secrets = Arc::new(Mutex::new(MemorySecrets::default()));
    let now = Arc::new(std::sync::atomic::AtomicU64::new(10_000));
    let devices = Arc::new(MemoryDevices::default());
    let auth = create_auth(&secrets, &devices, {
        let now = now.clone();
        move || now.load(std::sync::atomic::Ordering::Relaxed)
    });
    let code = auth.create_pairing_code().expect("pairing code");
    for _ in 0..5 {
        assert!(auth.pair("000000", "Guess").is_err());
    }
    assert!(auth.pair(&code.code, "Too late").is_err());

    let fresh = auth.create_pairing_code().expect("new code");
    let paired = auth.pair(&fresh.code, "Phone").expect("pair phone");
    now.store(
        paired.device.paired_at + 30 * 24 * 60 * 60 * 1000,
        std::sync::atomic::Ordering::Relaxed,
    );
    assert!(auth.authorize(&paired.token).is_none());

    let late = auth.create_pairing_code().expect("late code");
    now.store(late.expires_at, std::sync::atomic::Ordering::Relaxed);
    assert!(auth.pair(&late.code, "Late").is_err());
}

#[test]
fn capabilities_are_off_by_default_and_revocation_is_immediate() {
    let secrets = Arc::new(Mutex::new(MemorySecrets::default()));
    let auth = create_auth(&secrets, &Arc::new(MemoryDevices::default()), || 5_000);
    let code = auth.create_pairing_code().expect("pairing code");
    let paired = auth.pair(&code.code, "Browser").expect("pair browser");
    assert!(auth.can(&paired.token, "read"));
    assert!(!auth.can(&paired.token, "messages"));
    assert!(!auth.can(&paired.token, "approvals"));

    auth.set_capabilities(Capabilities {
        messages: true,
        answers: true,
        ..Capabilities::default()
    })
    .expect("set permissions");
    assert!(auth.can(&paired.token, "messages"));
    assert!(auth.can(&paired.token, "approvals"));
    assert!(auth.revoke(&paired.device.id));
    assert!(!auth.can(&paired.token, "read"));
}

#[test]
fn reloads_a_paired_device_using_only_its_protected_digest() {
    let secrets = Arc::new(Mutex::new(MemorySecrets::default()));
    let devices = Arc::new(MemoryDevices::default());
    let auth = create_auth(&secrets, &devices, || 12_000);
    let code = auth.create_pairing_code().expect("pairing code");
    let paired = auth
        .pair(&code.code, r"C:\Users\phone")
        .expect("pair browser");
    drop(auth);

    let restarted = create_auth(&secrets, &devices, || 13_000);
    assert_eq!(
        restarted
            .authorize(&paired.token)
            .expect("token loads")
            .name,
        r"C:\Users\phone"
    );
    assert!(restarted.revoke(&paired.device.id));
    assert!(restarted.authorize(&paired.token).is_none());
}

#[test]
fn rejects_empty_and_malformed_tokens_without_panicking() {
    let secrets = Arc::new(Mutex::new(MemorySecrets::default()));
    let auth = create_auth(&secrets, &Arc::new(MemoryDevices::default()), || 5_000);
    assert!(auth.authorize("").is_none());
    assert!(auth.authorize("مرحبا").is_none());
}

#[test]
fn requires_the_current_launch_secret_alongside_the_device_token() {
    let secrets = Arc::new(Mutex::new(MemorySecrets::default()));
    let auth = create_auth(&secrets, &Arc::new(MemoryDevices::default()), || 5_000);
    let code = auth.create_pairing_code().expect("pairing code");
    let paired = auth.pair(&code.code, "Browser").expect("pair browser");
    assert!(auth
        .authorize_with_launch_secret(&paired.token, "old-launch", "new-launch")
        .is_none());
    assert_eq!(
        auth.authorize_with_launch_secret(&paired.token, "current-launch", "current-launch")
            .expect("both credentials match"),
        paired.device
    );
}
