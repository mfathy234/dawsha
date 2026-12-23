//! The settings file: written whole or not at all, and never replaced when it cannot be read.

use dawsha_desktop::app::{load_settings_from, update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::settings_more::ReduceMotion;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-settings-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    dir
}

fn names(dir: &PathBuf) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("the folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into()
        })
        .collect()
}

#[test]
fn a_damaged_file_is_kept_aside_and_named() {
    for (name, text) in [("cut", "{\"fontSize\": 18, \"sh"), ("list", "[1]")] {
        let dir = temp_dir(name);
        let file = dir.join("settings.json");
        std::fs::write(&file, text).expect("a damaged file");
        let (settings, warnings) = load_settings_from(&file);
        assert_eq!(settings, Settings::default());
        let kept = names(&dir);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(kept[0].starts_with("settings.json.corrupt-"), "{kept:?}");
        assert_eq!(std::fs::read_to_string(dir.join(&kept[0])).unwrap(), text);
        assert!(
            warnings.len() == 1 && warnings[0].contains(&kept[0]),
            "{warnings:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[test]
fn a_missing_file_gives_the_defaults_without_a_warning() {
    let dir = temp_dir("missing");
    let (settings, warnings) = load_settings_from(&dir.join("settings.json"));
    assert_eq!((settings, warnings), (Settings::default(), vec![]));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_save_that_cannot_finish_leaves_the_old_file_whole() {
    let dir = temp_dir("atomic");
    let file = dir.join("settings.json");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = Some(file.clone());
    let _ = update(&mut app, Msg::FontSize(18.0));
    let before = std::fs::read_to_string(&file).expect("saved");
    assert_eq!(names(&dir), ["settings.json"], "no temporary file is left");
    // The temporary file cannot be written: a folder has its name.
    std::fs::create_dir(dir.join("settings.json.tmp")).expect("a folder");
    let _ = update(&mut app, Msg::FontSize(20.0));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert!(
        app.status.contains("Could not save settings"),
        "{}",
        app.status
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_unknown_or_missing_motion_choice_follows_windows() {
    let dir = temp_dir("motion");
    let file = dir.join("settings.json");
    for (text, choice) in [
        ("{}", ReduceMotion::Windows),
        ("{\"reduceMotion\": \"sometimes\"}", ReduceMotion::Windows),
        ("{\"reduceMotion\": 1}", ReduceMotion::Windows),
        ("{\"reduceMotion\": \"on\"}", ReduceMotion::On),
        ("{\"reduceMotion\": \"off\"}", ReduceMotion::Off),
    ] {
        std::fs::write(&file, text).expect("a settings file");
        let (settings, _) = load_settings_from(&file);
        assert_eq!(settings.more.reduce_motion, choice, "{text}");
    }
}
