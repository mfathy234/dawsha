//! Tests run with their own home and data folders (native/.cargo/config.toml), never the real ones.

use std::path::PathBuf;

fn under_test_home(value: Option<std::ffi::OsString>) -> bool {
    value.map(PathBuf::from).is_some_and(|path| {
        path.components()
            .any(|part| part.as_os_str() == "test-home")
    })
}

#[test]
fn data_and_home_folders_point_into_the_test_home() {
    assert!(under_test_home(Some(
        dawsha_supervisor::paths::data_dir().into_os_string()
    )));
    for name in [
        "USERPROFILE",
        "HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "DAWSHA_USER_DATA",
        "DAWSHA_CLAUDE_HOME",
    ] {
        assert!(
            under_test_home(std::env::var_os(name)),
            "{name} is not under target/test-home"
        );
    }
}
