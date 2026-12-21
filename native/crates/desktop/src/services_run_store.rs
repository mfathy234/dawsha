//! The run store behind the Services layout: the checkouts the window may run commands in, and the local commands saved for
//! them. The window writes the saved commands into the settings file, as Electron keeps them under `runCommands`.

use std::sync::{Arc, Mutex, MutexGuard};

use dawsha_services::known_folder::ProjectFolder;
use dawsha_services::run_commands::RunOverride;
use dawsha_services::run_service::RunStore;
use dawsha_services::ServiceResult;
use serde_json::Value;

use crate::settings::run_overrides_json;

#[derive(Default)]
struct Shared {
    folders: Mutex<Vec<String>>,
    overrides: Mutex<Vec<RunOverride>>,
}

/// The run store the run command service reads from. Clones share the same folders and saved commands.
#[derive(Clone, Default)]
pub struct SettingsRunStore {
    shared: Arc<Shared>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SettingsRunStore {
    /// Creates a store holding the local commands read from the settings file.
    pub fn with_overrides(overrides: Vec<RunOverride>) -> Self {
        let store = Self::default();
        store.set_overrides(overrides);
        store
    }

    /// Lets the run service accept a checkout: its project id is the folder itself. Folders already allowed are kept once.
    pub fn allow_folder(&self, folder: &str) {
        let mut folders = lock(&self.shared.folders);
        if !folders.iter().any(|known| known == folder) {
            folders.push(folder.to_string());
        }
    }

    /// Every local command saved, one entry per checkout.
    pub fn overrides(&self) -> Vec<RunOverride> {
        lock(&self.shared.overrides).clone()
    }

    /// Replaces every saved local command, as the settings file holds them.
    pub fn set_overrides(&self, overrides: Vec<RunOverride>) {
        *lock(&self.shared.overrides) = overrides;
    }
}

impl RunStore for SettingsRunStore {
    fn projects(&self) -> Vec<ProjectFolder> {
        lock(&self.shared.folders)
            .iter()
            .map(|folder| ProjectFolder {
                id: folder.clone(),
                folder: folder.clone(),
            })
            .collect()
    }

    fn saved_overrides(&self) -> Value {
        run_overrides_json(&self.overrides())
    }

    fn save_overrides(&self, overrides: Vec<RunOverride>) -> ServiceResult<()> {
        self.set_overrides(overrides);
        Ok(())
    }
}
