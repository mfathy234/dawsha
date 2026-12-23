//! When the browser's native page shows, and which answers it still takes. No web view is started.

use dawsha_browser::{BrowserEvent, PageBounds, Picked, PickedElement};
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::browser_ui::BrowserMsg;
use dawsha_desktop::files_ui::FilesBottomPanel;
use dawsha_desktop::settings::Settings;
use iced::window;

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
