//! Instruction-file reads and writes stay inside an isolated project folder.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::instruction_files::{self, FileName, SaveError};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("dawsha-instructions-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create isolated test folder");
    root
}

#[test]
fn reads_missing_and_existing_arabic_instruction_files() {
    let root = scratch("read").join("مشروع");
    fs::create_dir_all(&root).expect("create Arabic project folder");
    let missing = instruction_files::read(&root, FileName::Claude).expect("read missing file");
    assert!(!missing.exists);
    assert!(missing.content.is_empty());
    fs::write(root.join("CLAUDE.md"), "").expect("create empty file");
    let empty = instruction_files::read(&root, FileName::Claude).expect("read empty file");
    assert!(empty.exists);
    assert!(empty.content.is_empty());

    fs::write(root.join("AGENTS.md"), "# تعليمات\r\nUse Rust\r\n").expect("write fixture");
    let read = instruction_files::read(&root, FileName::Agents).expect("read existing file");
    assert!(read.exists);
    assert_eq!(read.content, "# تعليمات\r\nUse Rust\r\n");
    assert!(read.stamp.is_some());
    assert_eq!(
        instruction_files::to_lf(&read.content),
        "# تعليمات\nUse Rust\n"
    );
    assert_eq!(
        instruction_files::with_eol("first\nsecond\n", true),
        "first\r\nsecond\r\n"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn saves_inside_the_canonical_project_and_rejects_changed_files() {
    let root = scratch("save");
    let first = instruction_files::save(&root, FileName::Claude, "first\n", None, false)
        .expect("create instruction file");
    assert_eq!(
        fs::read_to_string(root.join("CLAUDE.md")).expect("read saved file"),
        "first\n"
    );

    fs::write(root.join("CLAUDE.md"), "outside edit\n").expect("change on disk");
    assert!(matches!(
        instruction_files::save(&root, FileName::Claude, "my edit\n", Some(first), false),
        Err(SaveError::Changed(_))
    ));
    assert_eq!(
        fs::read_to_string(root.join("CLAUDE.md")).expect("read conflicting file"),
        "outside edit\n"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn rejects_non_regular_files_and_content_over_the_electron_size_limit() {
    let root = scratch("invalid");
    fs::create_dir(root.join("AGENTS.md")).expect("make a directory target");
    assert!(instruction_files::read(&root, FileName::Agents).is_err());
    let huge = "x".repeat(instruction_files::MAX_BYTES + 1);
    assert!(matches!(
        instruction_files::save(&root, FileName::Claude, &huge, None, false),
        Err(SaveError::TooLarge(_))
    ));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn instruction_messages_drive_settings_rows_editor_and_named_conflict_dialog() {
    let root = scratch("window");
    fs::write(root.join("CLAUDE.md"), "# تعليمات\r\nKeep this file\r\n")
        .expect("write isolated instruction fixture");
    let claude = instruction_files::read(&root, FileName::Claude).expect("read test file");
    let agents = instruction_files::read(&root, FileName::Agents).expect("read missing file");
    let settings = Settings {
        folder: Some(root.display().to_string()),
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    app.show_settings = true;

    let _ = update(
        &mut app,
        Msg::InstructionsLoaded(vec![
            (FileName::Claude, Ok(claude.clone())),
            (FileName::Agents, Ok(agents)),
        ]),
    );
    assert!(app
        .instructions
        .entries
        .iter()
        .any(|entry| entry.name == FileName::Claude && entry.exists));
    let _settings_view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_settings_view);

    let _ = update(&mut app, Msg::InstructionOpened(Ok(claude)));
    assert_eq!(app.instructions.editing, Some(FileName::Claude));
    assert_eq!(app.instructions.original, "# تعليمات\nKeep this file\n");

    let _ = update(
        &mut app,
        Msg::InstructionSaved(Err(SaveError::Changed(
            "CLAUDE.md changed on disk since you opened it.".into(),
        ))),
    );
    assert!(app.instructions.conflict.is_some());
    let _ = update(&mut app, Msg::AskOverwriteInstruction);
    assert!(app.instructions.confirm_overwrite);
    let _dialog = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_dialog);

    let _ = update(&mut app, Msg::CancelOverwriteInstruction);
    app.instructions.editor = iced::widget::text_editor::Content::with_text("Unsaved edits");
    let _ = update(&mut app, Msg::AskDiscardInstruction);
    assert!(app.instructions.confirm_discard);
    let _discard_dialog = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_discard_dialog);
    let _ = fs::remove_dir_all(root);
}
