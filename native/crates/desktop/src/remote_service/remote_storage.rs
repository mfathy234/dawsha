//! Persistence adapter for paired-device records and secret material.

use super::RemoteStatus;
use dawsha_remote::{Device, DeviceRepository, PairingCode, RemoteAuth};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::Arc;
pub(super) fn send_state(
    auth: &RemoteAuth,
    statuses: &Sender<RemoteStatus>,
    pairing: Option<PairingCode>,
) {
    let devices = match auth.list_devices() {
        Ok(devices) => devices,
        Err(message) => {
            let _ = statuses.send(RemoteStatus::Notice(message));
            return;
        }
    };
    let capabilities = match auth.capabilities() {
        Ok(capabilities) => capabilities,
        Err(message) => {
            let _ = statuses.send(RemoteStatus::Notice(message));
            return;
        }
    };
    let _ = statuses.send(RemoteStatus::State {
        pairing,
        devices,
        capabilities,
    });
}

pub(super) fn create_auth(data_dir: &Path) -> Result<RemoteAuth, String> {
    let devices = Arc::new(FileDeviceRepository::new(
        data_dir.join("remote-devices.json"),
    ));
    let secrets = Box::new(crate::secrets::WindowsSecretStore::new(
        data_dir.join("remote-secrets"),
    ));
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .ok()
            .and_then(|millis| u64::try_from(millis).ok())
            .unwrap_or(0)
    };
    RemoteAuth::new(secrets, devices, now)
}

struct FileDeviceRepository {
    path: PathBuf,
}

impl FileDeviceRepository {
    fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl DeviceRepository for FileDeviceRepository {
    fn load(&self) -> Result<Vec<Device>, String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err("Paired-device data could not be read.".to_owned()),
        };
        let values: Vec<Value> =
            serde_json::from_str(&text).map_err(|_| "Paired-device data is invalid.".to_owned())?;
        values.iter().map(device_from_json).collect()
    }

    fn save(&self, devices: &[Device]) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| "Paired-device data could not be saved.".to_owned())?;
        }
        let values = devices.iter().map(device_to_json).collect::<Vec<_>>();
        let text = serde_json::to_string_pretty(&values)
            .map_err(|_| "Paired-device data could not be saved.".to_owned())?;
        // A crash during the write must not leave a damaged file behind.
        let temporary = self.path.with_extension("tmp");
        fs::write(&temporary, text)
            .and_then(|()| fs::rename(&temporary, &self.path))
            .map_err(|_| "Paired-device data could not be saved.".to_owned())
    }
}

fn device_from_json(value: &Value) -> Result<Device, String> {
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "Paired-device data is invalid.".to_owned())?;
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Paired-device data is invalid.".to_owned())?;
    let paired_at = value
        .get("pairedAt")
        .and_then(Value::as_u64)
        .ok_or_else(|| "Paired-device data is invalid.".to_owned())?;
    let last_seen_at = value
        .get("lastSeenAt")
        .and_then(Value::as_u64)
        .ok_or_else(|| "Paired-device data is invalid.".to_owned())?;
    Ok(Device {
        id: id.to_owned(),
        name: name.to_owned(),
        paired_at,
        last_seen_at,
    })
}

fn device_to_json(device: &Device) -> Value {
    serde_json::json!({
        "id": device.id,
        "name": device.name,
        "pairedAt": device.paired_at,
        "lastSeenAt": device.last_seen_at
    })
}
