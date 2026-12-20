//! Shared test helpers: a fake startup registry and temp folders named with the process id.

#![allow(dead_code)]

use dawsha_system::StartupRegistry;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// An in-memory registry. `ignore_approval_writes` mimics Task Manager keeping the entry off.
#[derive(Default)]
pub struct FakeRegistry {
    run: Mutex<HashMap<String, String>>,
    approval: Mutex<HashMap<String, Vec<u8>>>,
    pub ignore_approval_writes: bool,
}

impl FakeRegistry {
    pub fn with_run(name: &str, command: &str) -> Self {
        let registry = Self::default();
        registry
            .set_run_command(name, Some(command))
            .expect("fake write");
        registry
    }

    pub fn run_entries(&self) -> HashMap<String, String> {
        self.run.lock().expect("fake lock").clone()
    }

    pub fn approval_entries(&self) -> HashMap<String, Vec<u8>> {
        self.approval.lock().expect("fake lock").clone()
    }

    pub fn set_raw_approval(&self, name: &str, bytes: &[u8]) {
        self.approval
            .lock()
            .expect("fake lock")
            .insert(name.into(), bytes.to_vec());
    }
}

impl StartupRegistry for FakeRegistry {
    fn run_command(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.run.lock().map_err(|_| "lock")?.get(name).cloned())
    }

    fn set_run_command(&self, name: &str, command: Option<&str>) -> Result<(), String> {
        let mut run = self.run.lock().map_err(|_| "lock")?;
        match command {
            Some(command) => run.insert(name.into(), command.into()),
            None => run.remove(name),
        };
        Ok(())
    }

    fn approval(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.approval.lock().map_err(|_| "lock")?.get(name).cloned())
    }

    fn set_approval(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if self.ignore_approval_writes {
            return Ok(());
        }
        self.approval
            .lock()
            .map_err(|_| "lock")?
            .insert(name.into(), bytes.to_vec());
        Ok(())
    }
}

/// A folder under the system temp directory that is unique to this test process and name.
pub fn temp_folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dawsha-system-{name}-{}", std::process::id()))
}
