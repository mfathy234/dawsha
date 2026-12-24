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

#[test]
fn a_short_secret_never_shows_in_the_code_snippet_unless_asked_for() {
    let mut app = app();
    app.http.workspace = Some(json!({
        "globals": [{"key": "pin", "type": "secret", "currentValue": "zq7", "enabled": true}],
        "collections": [{"id": "c", "requests": {"r": {
            "id": "r", "name": "List", "method": "GET", "url": "https://example.test/{{pin}}",
            "params": [{"key": "k", "value": "{{pin}}", "enabled": true}],
            "headers": [{"key": "X-Pin", "value": "{{pin}}", "enabled": true}],
            "pathVariables": [], "body": {"type": "none"}, "settings": {},
            "auth": {"type": "basic", "username": "u", "password": "xw9"}}}}]
    }));
    app.http.collection_id = Some("c".to_owned());
    app.http.code_open = true;
    let _ = update(&mut app, Msg::Http(HttpMsg::SelectRequest("r".to_owned())));
    for language in ["curl", "fetch", "python", "csharp", "http"] {
        app.http.code_language = language.to_owned();
        app.http.include_secrets = true;
        let _ = update(&mut app, Msg::Http(HttpMsg::ToggleIncludeSecrets));
        let code = &app.http.code_text;
        assert!(code.contains("example.test"), "{language}: {code}");
        // dTp4dzk= is u:xw9 as basic authorization writes it.
        for secret in ["zq7", "xw9", "dTp4dzk="] {
            assert!(!code.contains(secret), "{language} shows {secret}: {code}");
        }
    }
    let _ = update(&mut app, Msg::Http(HttpMsg::ToggleIncludeSecrets));
    assert!(app.http.code_text.contains("zq7"));
}
