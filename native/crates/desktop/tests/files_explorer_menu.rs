//! The explorer's row menu keys, the preview tab and which folder a picked project shows.

use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMsg, LocationMenu};
use dawsha_desktop::settings::Settings;
use iced::keyboard::{self, key::Named, Key, Modifiers};

fn files_app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some("C:/work/shop".into());
    app.files.listing = Some(dawsha_files::ExplorerListing {
        files: vec!["src/a.ts".into(), "src/b.ts".into()],
        truncated: false,
        repo: false,
        prefix: String::new(),
        ignored: Vec::new(),
        ignored_more: 0,
    });
    app
}

fn send(app: &mut App, message: FilesMsg) {
    let _ = app::update(app, Msg::Files(message));
}

fn press(app: &mut App, key: Named, modifiers: Modifiers) -> iced::Task<Msg> {
    let key = Key::Named(key);
    app::update(
        app,
        Msg::Key(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
    )
}

fn tabs(app: &App) -> Vec<&str> {
    app.files.tabs.iter().map(|tab| tab.path.as_str()).collect()
}

fn edit(app: &mut App, path: &str) {
    let mut document = EditorDocument::from_bytes(b"x", path).expect("loads");
    document.editor.insert_text("kept ").expect("edits");
    app.files.editors.insert(path.to_string(), document);
}

#[test]
fn a_single_click_reuses_the_preview_tab_but_never_one_with_edits() {
    let mut app = files_app();
    send(&mut app, FilesMsg::OpenPreview("src/a.ts".into()));
    send(&mut app, FilesMsg::OpenPreview("src/b.ts".into()));
    assert_eq!(tabs(&app), ["src/b.ts"]);
    assert_eq!(app.files.preview_tab.as_deref(), Some("src/b.ts"));
    assert!(app.files.open_folders.contains("src"));
    assert_eq!(app.files.selected.as_deref(), Some("src/b.ts"));

    edit(&mut app, "src/b.ts");
    send(&mut app, FilesMsg::OpenPreview("src/a.ts".into()));
    assert_eq!(tabs(&app), ["src/b.ts", "src/a.ts"]);
    assert!(app.files.editors["src/b.ts"].is_dirty());
}

#[test]
fn a_tab_opened_for_good_stays() {
    let mut app = files_app();
    send(&mut app, FilesMsg::OpenPreview("src/a.ts".into()));
    send(&mut app, FilesMsg::OpenPinned("src/a.ts".into()));
    send(&mut app, FilesMsg::OpenPreview("src/b.ts".into()));
    assert_eq!(tabs(&app), ["src/a.ts", "src/b.ts"]);
}

#[test]
fn the_keyboard_opens_the_menu_and_delete_asks_first() {
    let mut app = files_app();
    app.files.selected = Some("src/a.ts".into());
    app.files.editor_focus = false;

    let task = press(&mut app, Named::F10, Modifiers::SHIFT);
    assert_eq!(task.units(), 1);
    send(&mut app, FilesMsg::RowMenu("src/a.ts".into(), false));
    assert!(app.files.row_menu.is_some());

    send(
        &mut app,
        FilesMsg::MenuPick(Box::new(FilesMsg::AskDelete(
            "src/a.ts".into(),
            dawsha_files::EntryKind::File,
        ))),
    );
    assert!(app.files.row_menu.is_none());
    assert!(app.files.dialog.is_some());

    let task = press(&mut app, Named::Delete, Modifiers::empty());
    assert_eq!(
        task.units(),
        0,
        "an open dialog keeps the tree's keys quiet"
    );
}

#[test]
fn a_chosen_project_stays_while_the_same_session_is_focused() {
    let mut app = files_app();
    send(&mut app, FilesMsg::LocationToggle(LocationMenu::Project));
    assert_eq!(app.files.location_menu, Some(LocationMenu::Project));
    send(&mut app, FilesMsg::ChooseFolder("C:/work/other".into()));
    assert!(app.files.location_menu.is_none());
    let _ = app::update(&mut app, Msg::Tick);
    assert_eq!(app.files.folder.as_deref(), Some("C:/work/other"));
}
