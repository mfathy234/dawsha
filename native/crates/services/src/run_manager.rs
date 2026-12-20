//! Decides which package manager runs a package.json, from its packageManager field and the lockfiles around it (discovery.ts).

use std::path::Path;

use serde_json::Value;

use crate::run_commands::RunManager;
use crate::run_discovery::Discovery;
use crate::run_paths::run_path;

const LOCKFILES: [(&str, RunManager); 6] = [
    ("package-lock.json", RunManager::Npm),
    ("npm-shrinkwrap.json", RunManager::Npm),
    ("pnpm-lock.yaml", RunManager::Pnpm),
    ("yarn.lock", RunManager::Yarn),
    ("bun.lock", RunManager::Bun),
    ("bun.lockb", RunManager::Bun),
];

/// What one folder says about its package manager: a declaration, the lockfiles it holds, or unsafe metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ManagerEvidence {
    pub(crate) declared: Option<RunManager>,
    pub(crate) declaration_present: bool,
    pub(crate) locks: Vec<RunManager>,
    pub(crate) invalid: bool,
}

fn declared_manager(value: &Value) -> Option<RunManager> {
    let text = value.as_str()?;
    let (name, _) = text.split_once('@')?;
    RunManager::parse(name)
}

impl Discovery {
    /// Reads the manager evidence of one folder, cached per folder.
    pub(crate) fn manager_evidence(&mut self, folder: &Path) -> ManagerEvidence {
        if let Some(cached) = self.managers.get(folder) {
            return cached.clone();
        }
        let evidence = self.gather_evidence(folder);
        self.managers.insert(folder.to_path_buf(), evidence.clone());
        evidence
    }

    fn gather_evidence(&mut self, folder: &Path) -> ManagerEvidence {
        let mut evidence = ManagerEvidence::default();
        match self.read_package(&folder.join("package.json")) {
            Ok(pkg) => {
                evidence.declaration_present = pkg
                    .as_ref()
                    .is_some_and(|map| map.contains_key("packageManager"));
                evidence.declared = pkg
                    .as_ref()
                    .and_then(|map| map.get("packageManager"))
                    .and_then(declared_manager);
            }
            Err(_) => evidence.invalid = true,
        }
        for (lock, manager) in LOCKFILES {
            let relative = self.relative_text(&folder.join(lock));
            match run_path(&self.root, &relative, false) {
                Ok(_) => {
                    if !evidence.locks.contains(&manager) {
                        evidence.locks.push(manager);
                    }
                }
                Err(error) if error.is_missing() => {}
                Err(_) => evidence.invalid = true,
            }
        }
        evidence
    }

    /// The manager a package at `folder` runs with, or `None` when the user must choose one. Warns about conflicts.
    pub(crate) fn package_manager(&mut self, folder: &Path, source: &str) -> Option<RunManager> {
        let mut current = folder.to_path_buf();
        let mut locks: Option<Vec<RunManager>> = None;
        let mut declared: Option<RunManager> = None;
        let mut unsupported = false;
        loop {
            if self.expired() {
                self.limited = true;
                return None;
            }
            let evidence = self.manager_evidence(&current);
            if evidence.invalid {
                self.warn(format!("{source}: package manager metadata is unavailable or unsafe; choose a manager explicitly."));
                return self.options.manager;
            }
            if locks.is_none() && !evidence.locks.is_empty() {
                locks = Some(evidence.locks.clone());
            }
            if evidence.declaration_present {
                declared = evidence.declared;
                unsupported = declared.is_none();
                break;
            }
            if current == self.root {
                break;
            }
            match current.parent() {
                Some(parent) => current = parent.to_path_buf(),
                None => break,
            }
        }
        let lock_list = locks.unwrap_or_default();
        let conflict = lock_list.len() > 1
            || declared.is_some_and(|d| lock_list.iter().any(|lock| *lock != d));
        if conflict {
            self.warn(format!("{source}: conflicting package managers; choose npm, pnpm, yarn, or bun explicitly."));
            self.options.manager?;
        }
        if unsupported {
            self.warn(format!(
                "{source}: unsupported packageManager; choose a manager explicitly."
            ));
            self.options.manager?;
        }
        self.options
            .manager
            .or(declared)
            .or(lock_list.first().copied())
            .or(Some(RunManager::Npm))
    }
}
