use dawsha_recordings::paths::{recordings_dir_in, user_data_dir_with};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: HashMap<String, OsString> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), OsString::from(v)))
        .collect();
    move |name: &str| map.get(name).cloned()
}

#[test]
fn the_override_wins_over_appdata() {
    let dir = user_data_dir_with(env(&[
        ("DAWSHA_USER_DATA", "D:\\custom"),
        ("APPDATA", "C:\\Users\\me\\AppData\\Roaming"),
    ]));
    assert_eq!(dir, PathBuf::from("D:\\custom"));
    assert_eq!(
        recordings_dir_in(&dir),
        PathBuf::from("D:\\custom").join("recordings")
    );
}

#[test]
fn the_default_is_the_dawsha_folder_under_appdata() {
    let dir = user_data_dir_with(env(&[("APPDATA", "C:\\Users\\me\\AppData\\Roaming")]));
    assert_eq!(
        dir,
        PathBuf::from("C:\\Users\\me\\AppData\\Roaming").join("Dawsha")
    );
}

#[test]
fn without_appdata_the_roaming_folder_is_found_from_userprofile_then_home() {
    let profile = user_data_dir_with(env(&[
        ("USERPROFILE", "C:\\Users\\me"),
        ("HOME", "/home/x"),
    ]));
    assert_eq!(
        profile,
        PathBuf::from("C:\\Users\\me")
            .join("AppData")
            .join("Roaming")
            .join("Dawsha")
    );
    let home = user_data_dir_with(env(&[("HOME", "/home/x"), ("APPDATA", "")]));
    assert_eq!(
        home,
        PathBuf::from("/home/x")
            .join("AppData")
            .join("Roaming")
            .join("Dawsha")
    );
}

#[test]
fn empty_override_is_ignored() {
    let dir = user_data_dir_with(env(&[("DAWSHA_USER_DATA", ""), ("APPDATA", "C:\\R")]));
    assert_eq!(dir, PathBuf::from("C:\\R").join("Dawsha"));
}
