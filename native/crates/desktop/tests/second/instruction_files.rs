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
fn rejects_non_regular_files_and_content_over_the_dawsha_1_size_limit() {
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

    let _open_task = update(&mut app, Msg::EditInstruction(FileName::Claude));
    let _ = update(
        &mut app,
        Msg::InstructionsLoadedFor {
            folder: root.display().to_string(),
            entries: vec![
                (FileName::Claude, Ok(claude.clone())),
                (FileName::Agents, Ok(agents)),
            ],
        },
    );
    assert!(app
        .instructions
        .entries
        .iter()
        .any(|entry| entry.name == FileName::Claude && entry.exists));
    let _settings_view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_settings_view);

    let _open_task = update(&mut app, Msg::EditInstruction(FileName::Claude));
    let _ = update(
        &mut app,
        Msg::InstructionOpenedFor {
            folder: root.display().to_string(),
            name: FileName::Claude,
            result: Ok(claude),
        },
    );
    assert_eq!(app.instructions.editing, Some(FileName::Claude));
    assert_eq!(app.instructions.original, "# تعليمات\nKeep this file\n");

    let _ = update(
        &mut app,
        Msg::InstructionSavedFor {
            folder: root.display().to_string(),
            name: FileName::Claude,
            sent: "# تعليمات\nKeep this file\n".into(),
            result: Err(SaveError::Changed(
                "CLAUDE.md changed on disk since you opened it.".into(),
            )),
        },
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

#[test]
fn a_save_reply_keeps_text_typed_after_the_save_started_unsaved() {
    let root = scratch("late-save");
    fs::write(root.join("CLAUDE.md"), "before\n").expect("source file");
    let mut app = App::new(
        None,
        String::new(),
        Settings {
            folder: Some(root.display().to_string()),
            ..Settings::default()
        },
    );
    let read = instruction_files::read(&root, FileName::Claude).expect("read file");
    let _open_task = update(&mut app, Msg::EditInstruction(FileName::Claude));
    let _ = update(
        &mut app,
        Msg::InstructionOpenedFor {
            folder: root.display().to_string(),
            name: FileName::Claude,
            result: Ok(read),
        },
    );
    app.instructions.editor = iced::widget::text_editor::Content::with_text("sent\n");
    let _save_task = update(&mut app, Msg::SaveInstruction);
    app.instructions.editor = iced::widget::text_editor::Content::with_text("typed later\n");

    let _ = update(
        &mut app,
        Msg::InstructionSavedFor {
            folder: root.display().to_string(),
            name: FileName::Claude,
            sent: "sent\n".into(),
            result: Ok(instruction_files::Stamp {
                modified_ms: 22,
                size: 5,
            }),
        },
    );

    assert_eq!(app.instructions.original, "sent\n");
    assert_eq!(app.instructions.editor.text(), "typed later\n");
    assert!(instruction_files::is_dirty(&app.instructions));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_file_read_reply_is_ignored_after_the_person_types() {
    let root = scratch("typed-while-reading");
    fs::write(root.join("CLAUDE.md"), "from disk\n").expect("source file");
    let mut app = App::new(
        None,
        String::new(),
        Settings {
            folder: Some(root.display().to_string()),
            ..Settings::default()
        },
    );
    let _open_task = update(&mut app, Msg::EditInstruction(FileName::Claude));
    app.instructions.editor =
        iced::widget::text_editor::Content::with_text("typed while waiting\n");

    let _ = update(
        &mut app,
        Msg::InstructionOpenedFor {
            folder: root.display().to_string(),
            name: FileName::Claude,
            result: instruction_files::read(&root, FileName::Claude),
        },
    );

    assert_eq!(app.instructions.editor.text(), "typed while waiting\n");
    assert_eq!(app.instructions.editing, None);
    assert!(app.instructions.opening.is_none());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn project_changes_discard_or_confirm_the_document_and_ignore_late_reads() {
    let first = scratch("project-a");
    let second = scratch("project-b");
    fs::write(first.join("CLAUDE.md"), "project A\n").expect("project A file");
    let mut app = App::new(
        None,
        String::new(),
        Settings {
            folder: Some(first.display().to_string()),
            ..Settings::default()
        },
    );
    let _open_task = update(&mut app, Msg::EditInstruction(FileName::Claude));
    let read = instruction_files::read(&first, FileName::Claude).expect("read A");
    let _ = update(
        &mut app,
        Msg::InstructionOpenedFor {
            folder: first.display().to_string(),
            name: FileName::Claude,
            result: Ok(read),
        },
    );
    app.instructions.editor = iced::widget::text_editor::Content::with_text("edited A\n");

    let _ = update(&mut app, Msg::UseFolder(second.display().to_string()));

    assert!(app.instructions.confirm_discard);
    assert_eq!(
        app.settings.folder.as_deref(),
        Some(first.to_str().expect("A path"))
    );
    let _ = update(&mut app, Msg::ConfirmDiscardInstruction);
    assert_eq!(
        app.settings.folder.as_deref(),
        Some(second.to_str().expect("B path"))
    );
    assert!(app.instructions.editing.is_none());
    let late = instruction_files::read(&first, FileName::Claude).expect("late A result");
    let _ = update(
        &mut app,
        Msg::InstructionOpenedFor {
            folder: first.display().to_string(),
            name: FileName::Claude,
            result: Ok(late),
        },
    );
    assert!(app.instructions.editing.is_none());

    let _ = fs::remove_dir_all(first);
    let _ = fs::remove_dir_all(second);
}

#[test]
fn reload_with_unsaved_instruction_edits_requires_discard_confirmation() {
    let root = scratch("reload-confirm");
    fs::write(root.join("AGENTS.md"), "old\n").expect("source file");
    let mut app = App::new(
        None,
        String::new(),
        Settings {
            folder: Some(root.display().to_string()),
            ..Settings::default()
        },
    );
    let _open_task = update(&mut app, Msg::EditInstruction(FileName::Agents));
    let read = instruction_files::read(&root, FileName::Agents).expect("read file");
    let _ = update(
        &mut app,
        Msg::InstructionOpenedFor {
            folder: root.display().to_string(),
            name: FileName::Agents,
            result: Ok(read),
        },
    );
    app.instructions.editor = iced::widget::text_editor::Content::with_text("mine\n");

    let _ = update(&mut app, Msg::ReloadInstruction);

    assert!(app.instructions.confirm_discard);
    assert!(app.instructions.pending_reload);
    assert_eq!(app.instructions.editor.text(), "mine\n");
    let _ = fs::remove_dir_all(root);
}
