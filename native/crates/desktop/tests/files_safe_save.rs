//! Saving never overwrites what another program wrote, and never calls unsent text saved.
use dawsha_desktop::app::files::editor::{DiskNotice, EditorDocument};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::files_load::{
    read_open_files, save_editor, DiskStamp, SaveFailure, Saved, WorkspaceGuard,
};
use dawsha_desktop::files_ui::{CloseChoice, DiskChoice, FilesMsg};
use dawsha_desktop::settings::Settings;
use iced::keyboard::{self, key::Named, Key, Location, Modifiers};
use std::fs;
use std::path::{Path, PathBuf};

fn project(name: &str, bytes: &[u8]) -> (PathBuf, String) {
    let folder =
        std::env::temp_dir().join(format!("dawsha-safe-save-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("temp project creates");
    fs::write(folder.join("note.txt"), bytes).expect("fixture writes");
    let text = folder.to_str().expect("temp path is UTF-8").to_string();
    (folder, text)
}

fn open(folder: &str, path: &str) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.files.folder = Some(folder.to_string());
    app.files.open_tab(path, None);
    let bytes = fs::read(Path::new(folder).join(path)).expect("fixture reads");
    let document = EditorDocument::from_bytes(&bytes, path).expect("fixture loads");
    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded(path.to_string(), Ok(document))),
    );
    app
}

fn send(app: &mut App, message: FilesMsg) {
    let _ = update(app, Msg::Files(message));
}

fn type_text(app: &mut App, text: &str) {
    send(app, FilesMsg::EditorPaste(text.to_string()));
}

fn doc(app: &App) -> &EditorDocument {
    app.files.editors.get("note.txt").expect("document is open")
}

/// Starts a save and returns what its worker would send back.
fn start_save(app: &mut App, folder: &str) -> (Vec<u8>, Result<Saved, SaveFailure>) {
    let document = doc(app);
    let sent = document.editor.to_bytes();
    let original = document.saved_text.clone();
    let stamp = document.disk;
    send(app, FilesMsg::SaveActive);
    let result = save_editor(folder, "note.txt", &sent, &original, Some(stamp));
    (sent, result)
}

fn finish_save(app: &mut App, sent: Vec<u8>, result: Result<Saved, SaveFailure>) {
    send(
        app,
        FilesMsg::EditorSaved("note.txt".to_string(), sent, result),
    );
}

fn save(app: &mut App, folder: &str) {
    let (sent, result) = start_save(app, folder);
    finish_save(app, sent, result);
}

fn disk(folder: &Path) -> String {
    fs::read_to_string(folder.join("note.txt")).expect("file reads")
}

#[test]
fn an_outside_change_blocks_the_save_and_the_disk_keeps_the_other_text() {
    let (folder, root) = project("blocked", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "mine ");
    fs::write(folder.join("note.txt"), "theirs").expect("outside write");

    save(&mut app, &root);

    assert_eq!(disk(&folder), "theirs");
    assert!(doc(&app).is_dirty());
    assert_eq!(doc(&app).editor.text(), "mine one");
    let dialog = app.files.disk_dialog.as_ref().expect("dialog opens");
    assert_eq!(dialog.path, "note.txt");
    assert_eq!(dialog.seen, Some(DiskStamp::of(b"theirs")));
}

#[test]
fn overwrite_writes_only_over_what_the_dialog_saw() {
    let (folder, root) = project("overwrite", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "mine ");
    fs::write(folder.join("note.txt"), "theirs").expect("outside write");
    save(&mut app, &root);
    let seen = app.files.disk_dialog.as_ref().expect("dialog opens").seen;
    let sent = doc(&app).editor.to_bytes();

    send(&mut app, FilesMsg::DiskChoice(DiskChoice::Overwrite));
    assert!(app.files.disk_dialog.is_none());
    let result = save_editor(&root, "note.txt", &sent, &doc(&app).saved_text, seen);
    finish_save(&mut app, sent, result);

    assert_eq!(disk(&folder), "mine one");
    assert!(!doc(&app).is_dirty());
}

#[test]
fn a_second_change_after_the_dialog_opened_still_refuses() {
    let (folder, root) = project("twice", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "mine ");
    fs::write(folder.join("note.txt"), "theirs").expect("outside write");
    save(&mut app, &root);
    let seen = app.files.disk_dialog.as_ref().expect("dialog opens").seen;
    fs::write(folder.join("note.txt"), "newer").expect("second outside write");
    let sent = doc(&app).editor.to_bytes();

    send(&mut app, FilesMsg::DiskChoice(DiskChoice::Overwrite));
    let result = save_editor(&root, "note.txt", &sent, &doc(&app).saved_text, seen);
    finish_save(&mut app, sent, result);

    assert_eq!(disk(&folder), "newer");
    let again = app.files.disk_dialog.as_ref().expect("dialog opens again");
    assert_eq!(again.seen, Some(DiskStamp::of(b"newer")));
}

#[test]
fn the_same_content_with_a_newer_time_saves() {
    let (folder, root) = project("touched", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "mine ");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(folder.join("note.txt"))
        .and_then(|file| file.set_modified(later))
        .expect("time changes");

    save(&mut app, &root);

    assert_eq!(disk(&folder), "mine one");
    assert!(app.files.disk_dialog.is_none());
}

#[test]
fn text_typed_during_a_save_stays_unsaved_and_the_close_waits() {
    let (folder, root) = project("typing", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "a");
    send(&mut app, FilesMsg::CloseTab(0));
    send(&mut app, FilesMsg::CloseChoice(CloseChoice::Save));
    let sent = doc(&app).editor.to_bytes();
    let result = save_editor(
        &root,
        "note.txt",
        &sent,
        &doc(&app).saved_text,
        Some(doc(&app).disk),
    );
    type_text(&mut app, "b");
    finish_save(&mut app, sent, result);

    assert_eq!(disk(&folder), "aone");
    assert!(doc(&app).is_dirty());
    assert_eq!(app.files.tabs.len(), 1);
    assert_eq!(app.files.close_after_save, None);
}

#[test]
fn undoing_during_a_save_leaves_the_document_unsaved() {
    let (_, root) = project("undo", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "a");
    let (sent, result) = start_save(&mut app, &root);
    app.files
        .editors
        .get_mut("note.txt")
        .map(|document| document.editor.undo())
        .expect("document is open")
        .expect("undo applies");

    finish_save(&mut app, sent, result);

    assert!(doc(&app).is_dirty());
}

#[test]
fn a_close_waiting_on_a_save_closes_its_own_tab_after_tabs_move() {
    let (folder, root) = project("close", b"one");
    fs::write(folder.join("other.txt"), "other").expect("fixture writes");
    let mut app = open(&root, "note.txt");
    app.files.open_tab("other.txt", None);
    app.files.tabs.swap(0, 1);
    app.files.active = Some(1);
    type_text(&mut app, "a");
    send(&mut app, FilesMsg::CloseTab(1));
    send(&mut app, FilesMsg::CloseChoice(CloseChoice::Save));
    let sent = doc(&app).editor.to_bytes();
    let result = save_editor(
        &root,
        "note.txt",
        &sent,
        &doc(&app).saved_text,
        Some(doc(&app).disk),
    );
    app.files.tabs.swap(0, 1);

    finish_save(&mut app, sent, result);

    assert_eq!(app.files.tabs.len(), 1);
    assert_eq!(app.files.tabs[0].path, "other.txt");
    assert!(!app.files.editors.contains_key("note.txt"));
}

#[test]
fn a_deleted_file_is_not_written_back_until_it_is_chosen() {
    let (folder, root) = project("deleted", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "a");
    fs::remove_file(folder.join("note.txt")).expect("outside delete");

    save(&mut app, &root);

    assert!(!folder.join("note.txt").exists());
    assert_eq!(
        app.files.disk_dialog.as_ref().map(|dialog| dialog.seen),
        Some(None)
    );
    let sent = doc(&app).editor.to_bytes();
    send(&mut app, FilesMsg::DiskChoice(DiskChoice::Overwrite));
    let result = save_editor(&root, "note.txt", &sent, &doc(&app).saved_text, None);
    finish_save(&mut app, sent, result);
    assert_eq!(disk(&folder), "aone");
}

#[test]
fn recreating_refuses_when_the_file_came_back() {
    let (folder, root) = project("returned", b"one");

    let result = save_editor(&root, "note.txt", b"mine", "one", None);

    assert_eq!(
        result,
        Err(SaveFailure::Changed(Some(DiskStamp::of(b"one"))))
    );
    assert_eq!(disk(&folder), "one");
}

#[test]
fn crlf_bom_and_arabic_text_survive_a_checked_save() {
    let original = "\u{FEFF}مرحبا\r\nworld\r\n".as_bytes();
    let (folder, root) = project("arabic", original);
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "أ");

    save(&mut app, &root);

    assert_eq!(disk(&folder), "\u{FEFF}أمرحبا\r\nworld\r\n");
    assert!(!doc(&app).is_dirty());
    type_text(&mut app, "ب");
    save(&mut app, &root);
    assert!(app.files.disk_dialog.is_none());
}

#[test]
fn an_unedited_document_reloads_and_an_edited_one_shows_the_notice() {
    let (folder, root) = project("watch", b"one");
    let mut app = open(&root, "note.txt");
    fs::write(folder.join("note.txt"), "two").expect("outside write");
    let seen = read_open_files(&root, vec![("note.txt".to_string(), doc(&app).disk)]);
    send(&mut app, FilesMsg::DiskRead(root.clone(), seen));
    assert_eq!(doc(&app).editor.text(), "two");
    assert!(!doc(&app).is_dirty());
    assert_eq!(doc(&app).notice, None);

    type_text(&mut app, "mine ");
    fs::write(folder.join("note.txt"), "three").expect("outside write");
    let seen = read_open_files(&root, vec![("note.txt".to_string(), doc(&app).disk)]);
    send(&mut app, FilesMsg::DiskRead(root.clone(), seen));
    assert_eq!(doc(&app).editor.text(), "mine two");
    assert_eq!(doc(&app).notice, Some(DiskNotice::Changed));

    fs::remove_file(folder.join("note.txt")).expect("outside delete");
    let seen = read_open_files(&root, vec![("note.txt".to_string(), doc(&app).disk)]);
    send(&mut app, FilesMsg::DiskRead(root.clone(), seen));
    assert_eq!(doc(&app).notice, Some(DiskNotice::Deleted));
}

#[test]
fn reload_from_the_dialog_takes_the_disk_text() {
    let (folder, root) = project("reload", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "mine ");
    fs::write(folder.join("note.txt"), "theirs").expect("outside write");
    send(&mut app, FilesMsg::DiskReview("note.txt".to_string()));

    send(&mut app, FilesMsg::DiskChoice(DiskChoice::Reload));

    assert_eq!(doc(&app).editor.text(), "theirs");
    assert!(!doc(&app).is_dirty());
    assert!(app.files.disk_dialog.is_none());
}

#[test]
fn merge_puts_the_result_in_the_editor_and_writes_nothing() {
    let (folder, root) = project("merge", b"one\nkeep\nlast\n");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "mine ");
    fs::write(folder.join("note.txt"), "one\nkeep\nlast theirs\n").expect("outside write");
    send(&mut app, FilesMsg::DiskReview("note.txt".to_string()));
    send(&mut app, FilesMsg::DiskChoice(DiskChoice::Merge));

    send(&mut app, FilesMsg::ScmSaveConflict);

    assert_eq!(doc(&app).editor.text(), "mine one\nkeep\nlast theirs\n");
    assert!(doc(&app).is_dirty());
    assert_eq!(disk(&folder), "one\nkeep\nlast theirs\n");
    save(&mut app, &root);
    assert_eq!(disk(&folder), "mine one\nkeep\nlast theirs\n");
}

#[test]
fn escape_cancels_the_disk_dialog_and_enter_does_nothing() {
    let (folder, root) = project("keys", b"one");
    let mut app = open(&root, "note.txt");
    type_text(&mut app, "a");
    fs::write(folder.join("note.txt"), "theirs").expect("outside write");
    save(&mut app, &root);
    let press = |key: Named| {
        Msg::Key(keyboard::Event::KeyPressed {
            key: Key::Named(key),
            modified_key: Key::Named(key),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: Location::Standard,
            modifiers: Modifiers::default(),
            text: None,
            repeat: false,
        })
    };

    let _ = update(&mut app, press(Named::Enter));
    assert!(app.files.disk_dialog.is_some());
    let _ = update(&mut app, press(Named::Escape));

    assert!(app.files.disk_dialog.is_none());
    assert_eq!(doc(&app).notice, Some(DiskNotice::Changed));
    assert_eq!(disk(&folder), "theirs");
    assert!(doc(&app).is_dirty());
}

#[test]
fn a_workspace_changed_on_disk_is_not_overwritten() {
    let (folder, _) = project("workspace", b"one");
    let guard = WorkspaceGuard::default();
    guard.remember(&folder);
    fs::write(folder.join("added.json"), "{}").expect("outside write");

    let blocked = guard.save(&folder, || Ok(()));
    assert!(blocked.is_err());

    guard.remember(&folder);
    assert_eq!(
        guard.save(&folder, || fs::write(folder.join("mine.json"), "{}")
            .map_err(|error| error.to_string())),
        Ok(())
    );
    assert_eq!(guard.save(&folder, || Ok(())), Ok(()));
}

#[test]
fn a_shorter_or_longer_save_leaves_exactly_the_new_text() {
    let (folder, root) = project("lengths", b"a much longer first text\n");
    let mut stamp = DiskStamp::of(b"a much longer first text\n");
    for text in ["short\n", "now it is longer than it ever was before\n", ""] {
        let saved = save_editor(&root, "note.txt", text.as_bytes(), "", Some(stamp))
            .expect("the disk is as expected");
        assert_eq!(disk(&folder), text);
        stamp = saved.stamp;
    }
}
