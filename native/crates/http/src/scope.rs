//! Keeps what this computer remembers for one workspace out of every other one.

use crate::SecretProvider;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const PERSONAL: &str = "personal";

/// The name one workspace's machine data is kept under.
pub fn workspace_key(project: Option<&str>) -> String {
    let Some(project) = project else {
        return PERSONAL.to_owned();
    };
    let folder = Path::new(project);
    let resolved = dawsha_core::local_path::is_local(folder)
        .then(|| std::fs::canonicalize(folder).ok())
        .flatten()
        .map_or_else(|| project.to_owned(), |path| path.display().to_string());
    let name = resolved.trim_start_matches(r"\\?\").replace('/', "\\");
    Sha256::digest(name.trim_end_matches('\\').to_lowercase().as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The machine file of one workspace under `data`. The file every workspace used to share moves to
/// the personal workspace and to no project.
pub fn machine_file(data: &Path, project: Option<&str>) -> PathBuf {
    let folder = data.join("http-machine");
    let file = folder.join(format!("{}.json", workspace_key(project)));
    let shared = data.join("http-machine.json");
    if project.is_none() && !file.exists() && shared.is_file() {
        // A failed move leaves the old file for the next try.
        let _ = std::fs::create_dir_all(&folder).and_then(|()| std::fs::rename(&shared, &file));
    }
    file
}

/// The secrets of one workspace.
pub struct WorkspaceSecrets<'a> {
    provider: &'a dyn SecretProvider,
    key: String,
}

impl<'a> WorkspaceSecrets<'a> {
    /// Narrows `provider` to the workspace of `project`.
    pub fn new(provider: &'a dyn SecretProvider, project: Option<&str>) -> Self {
        Self {
            provider,
            key: workspace_key(project),
        }
    }

    fn scoped(&self, scope: &str) -> String {
        format!("{}/{scope}", self.key)
    }
}

impl SecretProvider for WorkspaceSecrets<'_> {
    fn get(&self, scope: &str, key: &str) -> Result<Option<String>, String> {
        let scoped = self.scoped(scope);
        if let Some(value) = self.provider.get(&scoped, key)? {
            return Ok(Some(value));
        }
        // Saved before secrets belonged to a workspace: only the personal one takes them over.
        if self.key != PERSONAL {
            return Ok(None);
        }
        let old = self.provider.get(scope, key)?;
        if let Some(value) = &old {
            self.provider.set(&scoped, key, value)?;
        }
        Ok(old)
    }

    fn set(&self, scope: &str, key: &str, value: &str) -> Result<(), String> {
        self.provider.set(&self.scoped(scope), key, value)
    }
}
