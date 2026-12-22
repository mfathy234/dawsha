use dawsha_desktop::startup::{is_supported, read, run, write, write_hidden, RUN_VALUE_NAME};
use dawsha_system::StartupRegistry;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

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
fn enabling_uses_the_native_value_name_and_never_the_electron_one() {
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
fn hidden_startup_adds_only_the_native_hidden_argument() {
    let registry = FakeRegistry::default();
    assert!(write_hidden(&registry, EXE, true, true).expect("hidden startup is written"));
    assert_eq!(
        registry
            .run
            .borrow()
            .get(RUN_VALUE_NAME)
            .map(String::as_str),
        Some(format!("\"{EXE}\" --hidden").as_str())
    );
    assert!(write_hidden(&registry, EXE, true, false).expect("visible startup is written"));
    assert_eq!(
        registry
            .run
            .borrow()
            .get(RUN_VALUE_NAME)
            .map(String::as_str),
        Some(format!("\"{EXE}\"").as_str())
    );
}

#[test]
fn an_entry_that_task_manager_turned_off_reads_as_disabled() {
    let registry = FakeRegistry::default();
    write(&registry, EXE, true).expect("enabled");
    registry
        .set_approval(RUN_VALUE_NAME, &[3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
        .expect("approval is stored");
    assert!(!read(&registry, EXE).expect("read"));
}

#[test]
fn an_entry_for_another_program_is_not_this_app() {
    let registry = FakeRegistry::default();
    registry
        .set_run_command(RUN_VALUE_NAME, Some(r#""C:\Other\other.exe""#))
        .expect("stored");
    assert!(!read(&registry, EXE).expect("read"));
}

#[test]
fn a_development_build_never_touches_the_registry() {
    let registry = FakeRegistry::default();
    let state = run(&registry, EXE, false, Some(true)).expect("no-op");
    assert!(!state.supported && !state.enabled);
    assert!(registry.writes.borrow().is_empty());
}

#[test]
fn only_an_installed_windows_build_is_supported() {
    assert!(is_supported(true, Path::new(EXE)));
    assert!(!is_supported(
        true,
        Path::new(r"C:\Dev\dawsha\native\target\debug\dawsha-native.exe")
    ));
    assert!(!is_supported(false, Path::new(EXE)));
}
