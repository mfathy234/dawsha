use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::files_ui::{BrowserMsg, FilesMode, FilesMsg};
use dawsha_desktop::settings::Settings;

fn app() -> App {
    App::new(None, String::new(), Settings::default())
}

#[test]
fn browser_address_refusal_and_site_data_confirmation_are_reachable_from_window_messages() {
    let mut app = app();
    app.files.mode = FilesMode::Browser;
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Address(
            "file:///C:/Users/test/page.html".to_string(),
        ))),
    ));
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Navigate)),
    ));
    assert_eq!(
        app.files.browser.failure.as_deref(),
        Some("Only http and https addresses can be opened.")
    );

    app.files.browser.open = true;
    app.files.browser.request = 9;
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::AskClear)),
    ));
    assert!(app.files.browser.clear_confirm);
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::ClearChoice(false))),
    ));
    assert!(!app.files.browser.clear_confirm);
}

#[test]
fn stale_page_events_are_ignored_and_close_forgets_the_live_page() {
    let mut app = app();
    app.files.browser.open = true;
    app.files.browser.request = 4;
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Event(
            3,
            dawsha_browser::BrowserEvent::Title("late title".to_string()),
        ))),
    ));
    assert!(app.files.browser.title.is_empty());

    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Command(
            dawsha_browser::Operation::Close,
        ))),
    ));
    assert!(!app.files.browser.open);
    assert!(app.files.browser.url.is_empty());
    assert_ne!(app.files.browser.request, 4);
}

#[test]
fn webview_permissions_are_denied_and_only_checked_web_popups_leave_the_pane() {
    assert!(!dawsha_browser::permission_allowed());
    assert!(dawsha_browser::popup_url_allowed(
        "https://example.com/help"
    ));
    assert!(!dawsha_browser::popup_url_allowed(
        "file:///C:/Users/test/secret"
    ));
    assert!(!dawsha_browser::popup_url_allowed(
        "https://user:pass@example.com"
    ));
}

#[test]
fn picker_ipc_event_reaches_the_browser_panel_state() {
    let mut app = app();
    app.files.browser.open = true;
    app.files.browser.request = 12;
    app.files.browser.picking = true;
    app.files.browser.pick_request = 13;
    let json = r#"{"tag":"button","id":"save","classes":["primary"],"name":"Save","text":"Save changes","selector":"button#save","bounds":{"x":12.0,"y":20.0,"width":90.0,"height":32.0}}"#;
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Event(
            12,
            dawsha_browser::BrowserEvent::Picked(13, json.to_string()),
        ))),
    ));
    assert!(!app.files.browser.picking);
    assert_eq!(
        app.files
            .browser
            .picked
            .as_ref()
            .map(|element| element.selector.as_str()),
        Some("button#save")
    );
}

#[test]
fn console_errors_and_missing_webview2_failures_reach_the_browser_panel() {
    let mut app = app();
    app.files.browser.open = true;
    app.files.browser.request = 20;
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Event(
            20,
            dawsha_browser::BrowserEvent::ConsoleError("خطأ في الصفحة".to_string()),
        ))),
    ));
    assert_eq!(app.files.browser.errors.len(), 1);
    assert_eq!(app.files.browser.errors[0], "خطأ في الصفحة");

    app.files.browser.open = false;
    let request = app.files.browser.request;
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Created(
            request,
            Err("The WebView2 runtime is not available. Install it from https://developer.microsoft.com/microsoft-edge/webview2/.".to_string()),
        ))),
    ));
    assert!(app
        .files
        .browser
        .failure
        .as_deref()
        .is_some_and(|text| text.contains("WebView2")));
}

#[test]
fn layout_bounds_and_hidden_overlay_cancel_an_active_pick() {
    let mut app = app();
    app.files.mode = FilesMode::Browser;
    app.files.browser.open = true;
    app.files.browser.picking = true;
    app.files.browser.pick_request = 5;
    let bounds = dawsha_desktop::browser::BrowserBounds {
        x: 18.0,
        y: 42.0,
        width: 640.0,
        height: 480.0,
    };
    drop(update(
        &mut app,
        Msg::Files(FilesMsg::Browser(BrowserMsg::Bounds(bounds, false))),
    ));
    assert_eq!(app.files.browser.bounds, Some(bounds));
    assert!(!app.files.browser.picking);
    assert_eq!(app.files.browser.pick_request, 6);
}
