//! When the browser's native page shows, and which answers it still takes. No web view is started.

use dawsha_browser::{BrowserEvent, PageBounds, Picked, PickedElement};
use dawsha_desktop::app::browser::wanted;
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::browser_ui::BrowserMsg;
use dawsha_desktop::files_ui::FilesBottomPanel;
use dawsha_desktop::settings::Settings;
use iced::{window, Point, Rectangle, Size};

fn stage() -> Rectangle {
    Rectangle::new(Point::new(10.0, 400.0), Size::new(600.0, 300.0))
}

fn app() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.main_window = Some(window::Id::unique());
    app.layout = Layout::Files;
    app.files.bottom_panel = FilesBottomPanel::Browser;
    app.files.bottom_panel_open = true;
    app.browser.open = true;
    app.browser.url = "http://localhost:5173/".to_string();
    app
}

fn shows(app: &App) -> bool {
    wanted(app).is_some_and(|(_, visible)| visible)
}

fn picked() -> Box<Picked> {
    Box::new(Picked {
        element: PickedElement {
            tag: "button".into(),
            id: String::new(),
            classes: Vec::new(),
            name: "Save".into(),
            text: "Save".into(),
            selector: "button".into(),
            bounds: PageBounds {
                x: 1.0,
                y: 1.0,
                width: 10.0,
                height: 10.0,
            },
        },
        png: Vec::new(),
    })
}

/// Something drawn over the page, and how it is opened.
type Overlay = (&'static str, fn(&mut App));

#[test]
fn a_finished_command_creates_no_new_command() {
    let mut app = app();
    let placed = update(&mut app, Msg::Browser(BrowserMsg::Stage(stage())));
    assert!(placed.units() > 0, "the page was placed");
    let id = app.browser.request;
    let done = update(&mut app, Msg::Browser(BrowserMsg::CommandDone(id, Ok(()))));
    assert_eq!(done.units(), 0);
}

#[test]
fn the_page_is_hidden_for_every_other_layout_and_every_overlay() {
    let mut front = app();
    front.browser.stage = Some(stage());
    assert!(shows(&front));
    for layout in [
        Layout::Grid,
        Layout::Focus,
        Layout::Chat,
        Layout::Home,
        Layout::Missions,
        Layout::Services,
        Layout::Delivery,
        Layout::TeamBoard,
        Layout::Tools,
        Layout::Http,
        Layout::Databases,
        Layout::Gallery,
    ] {
        let mut other = app();
        other.browser.stage = Some(stage());
        other.layout = layout;
        assert!(!shows(&other), "{layout:?}");
    }
    let overlays: [Overlay; 14] = [
        ("settings", |app| app.show_settings = true),
        ("view menu", |app| app.show_view_menu = true),
        ("folder menu", |app| app.show_folders = true),
        ("resume menu", |app| app.show_resume = true),
        ("new session menu", |app| app.show_new = true),
        ("more menu", |app| app.show_more = true),
        ("clipboard menu", |app| app.clips.open = true),
        ("notices menu", |app| app.notes.open = true),
        ("shell history", |app| app.shell_history.open = true),
        ("status notice", |app| app.status = "Failed".into()),
        ("go to file", |app| app.files.go_to_open = true),
        ("run picker", |app| app.files.debug.picker_open = true),
        ("closed panel", |app| app.files.bottom_panel_open = false),
        ("another tab", |app| {
            app.files.bottom_panel = FilesBottomPanel::Run
        }),
    ];
    for (name, open) in overlays {
        let mut covered = app();
        covered.browser.stage = Some(stage());
        open(&mut covered);
        assert!(!shows(&covered), "{name}");
    }
}

#[test]
fn an_answer_to_a_pick_is_dropped_after_the_address_changed() {
    let mut app = app();
    app.browser.picking = true;
    app.browser.pick_request = 3;
    app.browser.pick_url = app.browser.url.clone();
    let id = app.browser.request;
    let moved = BrowserEvent::Address {
        url: "http://localhost:5173/other".into(),
        back: true,
        forward: false,
    };
    drop(update(&mut app, Msg::Browser(BrowserMsg::Event(id, moved))));
    assert!(!app.browser.picking);
    let late = BrowserEvent::Picked(3, Ok(Some(picked())));
    drop(update(&mut app, Msg::Browser(BrowserMsg::Event(id, late))));
    let saved = BrowserMsg::PickSaved(3, Ok("element.png".into()), picked());
    drop(update(&mut app, Msg::Browser(saved)));
    assert!(app.browser.composer.is_none());
}
