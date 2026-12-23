use dawsha_core::portable::{check_writable, data_dir, pipe_suffix, root_beside, MARKER};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-portable-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    dir
}

#[test]
fn the_marker_keeps_data_beside_the_program_and_the_variable_still_wins() {
    let dir = scratch("marker");
    let exe = dir.join("dawsha-native.exe");
    let local = Some(OsString::from("local"));
    assert_eq!(root_beside(&exe), None);
    assert_eq!(
        data_dir(None, None, local.clone()),
        Path::new("local").join("DawshaNative")
    );

    std::fs::write(dir.join(MARKER), b"").expect("marker");
    let root = root_beside(&exe).expect("portable");
    assert_eq!(data_dir(None, Some(&root), local.clone()), dir.join("data"));
    assert_eq!(
        data_dir(Some("chosen".into()), Some(&root), local),
        PathBuf::from("chosen")
    );
    assert_ne!(pipe_suffix(&root), pipe_suffix(&dir.join("other")));
}

#[test]
fn a_data_folder_that_cannot_be_written_is_reported() {
    let dir = scratch("unwritable");
    std::fs::write(dir.join("data"), b"a file where the folder belongs").expect("file");
    assert!(check_writable(&dir.join("data")).is_err());
    assert!(check_writable(&dir.join("fine")).is_ok());
}
