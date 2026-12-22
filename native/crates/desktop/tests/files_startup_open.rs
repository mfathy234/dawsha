//! A project-relative startup file opens after the folder and file listing arrive.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn rendered_nodes(app: &App) -> usize {
    let mut element = view(app, window::Id::unique());
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available");
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &Limits::new(Size::ZERO, Size::new(1280.0, 800.0)),
    );
    count_nodes(&node)
}

fn count_nodes(node: &Node) -> usize {
    1 + node.children().iter().map(count_nodes).sum::<usize>()
}

#[test]
fn a_file_open_survives_a_differently_written_pane_folder_and_reads_the_file() {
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
    app.files.open_tab("src/keep.ts", None);
    let alternate = format!("{}/", folder.replace('\\', "/"));
    let mut pane = Pane::new(
        Snapshot {
            session: SessionId(1),
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 1,
            lines: vec![String::new()],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        },
        Kind::Shell,
    );
    pane.launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 1,
        started_at: 1,
        cwd: alternate,
    });
    app.panes.push(pane);
    let _tick = app::update(&mut app, Msg::Tick);
    assert_eq!(app.files.folder.as_deref(), Some(folder.as_str()));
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
    assert!(app.files.tabs.iter().any(|tab| tab.path == "src/keep.ts"));
    assert!(app.files.tabs.iter().any(|tab| tab.path == "src/cart.ts"));
    assert!(
        rendered_nodes(&app) > 0,
        "Files window did not render the open tab"
    );

    let document = dawsha_desktop::files_load::read_editor(&folder, "src/cart.ts")
        .expect("project-relative file should read");
    let _loaded = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("src/cart.ts".into(), Ok(document))),
    );
    assert_eq!(
        app.files.editors["src/cart.ts"].editor.text(),
        "export const price = ٤٢;"
    );
}

#[test]
fn open_requested_before_a_folder_is_selected_starts_listing_and_opens() {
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
    assert!(
        rendered_nodes(&app) > 0,
        "Files window did not render the open tab"
    );
    let document = dawsha_desktop::files_load::read_editor(&folder, "src/cart.ts")
        .expect("project-relative file should read");
    let _loaded = app::update(
        &mut app,
        Msg::Files(FilesMsg::EditorLoaded("src/cart.ts".into(), Ok(document))),
    );
    assert_eq!(
        app.files.editors["src/cart.ts"].editor.text(),
        "export const total = 42;"
    );
}
