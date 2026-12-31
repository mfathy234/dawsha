use dawsha_desktop::startup::{run, RUN_VALUE_NAME};
use dawsha_system::StartupRegistry;
use std::cell::RefCell;
use std::collections::HashMap;

const EXE: &str = r"C:\Program Files\Dawsha Native\dawsha-native.exe";

#[derive(Default)]
struct FakeRegistry {
    run: RefCell<HashMap<String, String>>,
    approval: RefCell<HashMap<String, Vec<u8>>>,
    writes: RefCell<Vec<String>>,
}

impl StartupRegistry for FakeRegistry {
    fn run_command(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.run.borrow().get(name).cloned())
    }

    fn set_run_command(&self, name: &str, command: Option<&str>) -> Result<(), String> {
        self.writes.borrow_mut().push(name.to_owned());
        match command {
            Some(command) => {
                self.run
                    .borrow_mut()
                    .insert(name.to_owned(), command.to_owned());
            }
            None => {
                self.run.borrow_mut().remove(name);
            }
        }
        Ok(())
    }

    fn approval(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.approval.borrow().get(name).cloned())
    }

    fn set_approval(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.writes.borrow_mut().push(format!("approval:{name}"));
        self.approval
            .borrow_mut()
            .insert(name.to_owned(), bytes.to_vec());
        Ok(())
    }
}

#[test]
fn enabling_uses_the_native_value_name_and_never_the_dawsha_1_one() {
    let registry = FakeRegistry::default();
    let state = run(&registry, EXE, true, Some(true)).expect("start with Windows is set");
    assert!(state.supported && state.enabled);
    assert_eq!(
        registry
            .run
            .borrow()
            .get(RUN_VALUE_NAME)
            .map(String::as_str),
        Some(format!("\"{EXE}\"").as_str())
    );
    assert_eq!(RUN_VALUE_NAME, "io.github.mfathy234.dawsha.native");
    let writes = registry.writes.borrow();
    assert!(writes.iter().all(|name| name.contains(RUN_VALUE_NAME)));
    assert!(!registry
        .run
        .borrow()
        .contains_key("io.github.mfathy234.dawsha"));
}

#[test]
fn disabling_removes_the_entry_and_records_the_choice_as_off() {
    let registry = FakeRegistry::default();
    run(&registry, EXE, true, Some(true)).expect("enabled");
    let state = run(&registry, EXE, true, Some(false)).expect("disabled");
    assert!(!state.enabled);
    assert!(!registry.run.borrow().contains_key(RUN_VALUE_NAME));
    assert_eq!(
        registry
            .approval
            .borrow()
            .get(RUN_VALUE_NAME)
            .map(Vec::as_slice)
            .and_then(|b| b.first()),
        Some(&3)
    );
}

#[test]
fn a_development_build_never_touches_the_registry() {
    let registry = FakeRegistry::default();
    let state = run(&registry, EXE, false, Some(true)).expect("no-op");
    assert!(!state.supported && !state.enabled);
    assert!(registry.writes.borrow().is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_development_build_never_makes_a_login_item() {
    use dawsha_desktop::startup::run_mac;
    let root = std::env::temp_dir().join(format!("dawsha-startup-{}", std::process::id()));
    let state = run_mac(&root, None, Some(true)).expect("no-op");
    assert!(!state.supported && !state.enabled);
    assert!(!root.exists());
    let app = std::path::Path::new("/Applications/Dawsha.app");
    let state = run_mac(&root, Some(app), Some(true));
    let read = run_mac(&root, Some(app), None);
    let _ = std::fs::remove_dir_all(&root);
    assert!(state.is_ok_and(|state| state.supported && state.enabled));
    assert!(read.is_ok_and(|state| state.enabled));
}
