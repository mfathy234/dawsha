//! Covers the HTTP runner, mock, console and shortcut window controls.

use dawsha_desktop::app::{
    http::{HttpMenu, HttpMsg, HttpPage},
    update, App, Msg,
};
use iced::keyboard::{key::Physical, Event, Key, Location, Modifiers};

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: Physical::Unidentified(iced::keyboard::key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

#[test]
fn bottom_bar_and_runner_controls_are_reachable() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );

    let _task = update(&mut app, Msg::Http(HttpMsg::ToggleConsole));
    assert!(app.http.console_open);
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Shortcuts))),
    );
    assert_eq!(app.http.menu, Some(HttpMenu::Shortcuts));
    app.layout = dawsha_desktop::app::Layout::Http;
    let _task = update(
        &mut app,
        Msg::Key(press(
            Key::Character("c".into()),
            Modifiers::CTRL | Modifiers::ALT,
        )),
    );
    assert!(!app.http.console_open);
    let _task = update(
        &mut app,
        Msg::Key(press(
            Key::Character("k".into()),
            Modifiers::CTRL | Modifiers::ALT,
        )),
    );
    assert!(app.http.code_open);

    let _task = update(&mut app, Msg::Http(HttpMsg::Navigate(HttpPage::Runner)));
    assert_eq!(app.http.page, HttpPage::Runner);
    let _task = update(
        &mut app,
        Msg::Http(HttpMsg::RunnerIterations("3".to_owned())),
    );
    assert_eq!(app.http.runner_iterations, Some(3));
    let _task = update(&mut app, Msg::Http(HttpMsg::RunnerStopOnFailure(true)));
    assert!(app.http.runner_stop_on_failure);

    let _task = update(&mut app, Msg::Http(HttpMsg::Navigate(HttpPage::Mocks)));
    assert_eq!(app.http.page, HttpPage::Mocks);
}
