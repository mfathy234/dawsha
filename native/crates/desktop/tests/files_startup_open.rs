//! A project-relative startup file opens after its folder and file listing arrive.

use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;

#[test]
fn a_file_open_waits_for_the_folder_then_reads_the_project_file() {
    let root = std::env::temp_dir().join(format!("dawsha-open-startup-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).expect("temp folder should be available");
    std::fs::write(root.join("src").join("cart.ts"), "export const price = ٤٢;")
        .expect("temp file should be writable");
    let folder = root.to_string_lossy().into_owned();
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.settings.folder = Some(folder.clone());

    let _listing_task = app::update(
        &mut app,
        Msg::Files(FilesMsg::Open("src/cart.ts".into(), None)),
    );
    assert_eq!(
        app.files
            .pending_open
            .as_ref()
            .map(|request| request.0.as_str()),
        Some("src/cart.ts")
    );

    let listing = dawsha_files::list_project(&folder, false).expect("temp project should list");
    let _read_task = app::update(
        &mut app,
        Msg::Files(FilesMsg::Listed(folder.clone(), Ok(listing))),
    );
    assert_eq!(app.files.active_path(), Some("src/cart.ts"));

    let document = dawsha_desktop::files_load::read_editor(&folder, "src/cart.ts")
        .expect("project-relative file should read");
    let _ = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("src/cart.ts".into(), Ok(document))),
    );
    assert_eq!(
        app.files
            .editors
            .get("src/cart.ts")
            .expect("the queued file should open")
            .editor
            .text(),
        "export const price = ٤٢;"
    );
}

#[test]
fn open_requested_before_native_folder_is_selected_starts_listing_and_opens() {
    let root = std::env::temp_dir().join(format!("dawsha-open-folder-race-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).expect("temp folder should be available");
    std::fs::write(root.join("src").join("cart.ts"), "export const total = 42;")
        .expect("temp file should be writable");
    let folder = root.to_string_lossy().into_owned();
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;

    let _open_task = app::update(
        &mut app,
        Msg::Files(FilesMsg::Open("src/cart.ts".into(), None)),
    );
    let _folder_task = app::update(&mut app, Msg::UseFolder(folder.clone()));
    assert_eq!(app.files.folder.as_deref(), Some(folder.as_str()));
    assert!(app.files.pending_open.is_some());

    let listing = dawsha_files::list_project(&folder, false).expect("temp project should list");
    let _read_task = app::update(
        &mut app,
        Msg::Files(FilesMsg::Listed(folder.clone(), Ok(listing))),
    );
    assert_eq!(app.files.active_path(), Some("src/cart.ts"));
    let document = dawsha_desktop::files_load::read_editor(&folder, "src/cart.ts")
        .expect("queued project file should read");
    let _loaded = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("src/cart.ts".into(), Ok(document))),
    );
    assert_eq!(
        app.files.editors["src/cart.ts"].editor.text(),
        "export const total = 42;"
    );
}
