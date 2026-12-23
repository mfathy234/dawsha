//! What must not be lost or approved by accident: a stored secret, a line typed for another project, an agent's request.

use dawsha_desktop::app::http::agents::{HttpAgentMsg, WindowHost};
use dawsha_desktop::app::http::HttpMsg;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_http::agent::{AgentAccess, AgentHost, Approval};
use iced::keyboard::{self, key::Named, Key};
use serde_json::json;
use std::time::Duration;

fn app() -> App {
    let mut settings = Settings::default();
    settings.http.access = AgentAccess::AskAll;
    let mut app = App::new(None, String::new(), settings);
    app.http.workspace = Some(json!({"collections": [], "environments": [], "globals": [
        {"key": "token", "type": "secret", "sharedValue": "", "currentValue": "kept-value",
            "enabled": true}]}));
    app
}

fn press(key: Key) -> Msg {
    Msg::Key(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[test]
fn an_empty_input_never_wipes_a_stored_secret() {
    let mut app = app();
    let _ = update(
        &mut app,
        Msg::Http(HttpMsg::VariableCard(Some("token".into()))),
    );
    let _ = update(&mut app, Msg::Http(HttpMsg::EditVariable));
    assert_eq!(app.http.variable_text.as_deref(), Some(""));
    let _ = update(&mut app, Msg::Http(HttpMsg::SaveVariable));
    assert_eq!(
        app.http.workspace.as_ref().unwrap()["globals"][0]["currentValue"],
        "kept-value"
    );
}

#[test]
fn typing_after_a_press_on_the_card_gives_the_keyboard_back() {
    let mut app = app();
    let _ = update(&mut app, Msg::Tick);
    let host = WindowHost {
        hub: app.http_agents.hub.clone(),
        panes: app.agents.host.clone(),
    };
    let asked = std::thread::spawn(move || {
        host.approve(Approval {
            pane_id: "1".into(),
            agent: "claude".into(),
            project: "shop".into(),
            environment_id: None,
            environment_name: "No environment".into(),
            method: "POST".into(),
            url: "https://api.example.test/orders".into(),
            body_preview: String::new(),
            request_name: None,
        })
    });
    while app.http_agents.hub.waiting().is_empty() {
        std::thread::sleep(Duration::from_millis(5));
    }
    let id = app.http_agents.hub.front().unwrap().0.id;
    let _ = update(&mut app, Msg::Tick);
    let _ = update(&mut app, Msg::HttpAgents(HttpAgentMsg::Keyboard(id, true)));
    // Too soon to allow, and a letter releases the card.
    let _ = update(&mut app, press(Key::Named(Named::Enter)));
    assert_eq!(app.http_agents.hub.waiting().len(), 1);
    let _ = update(&mut app, press(Key::Character("a".into())));
    assert_eq!(app.http_agents.keys, None);
    std::thread::sleep(Duration::from_millis(600));
    let _ = update(&mut app, press(Key::Named(Named::Enter)));
    assert_eq!(app.http_agents.hub.waiting().len(), 1);
    app.http_agents.hub.close_all();
    assert!(!asked.join().unwrap());
}
