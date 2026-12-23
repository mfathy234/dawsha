//! What must not leak or go out: a kept example hides secrets, and "Edit first" denies the agent's own request.

use dawsha_desktop::app::http::agents::{HttpAgentMsg, WindowHost};
use dawsha_desktop::app::http::HttpMsg;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_http::agent::{AgentAccess, AgentHost, Approval};
use iced::widget::text_editor;
use serde_json::json;
use std::time::Duration;

fn app() -> App {
    let mut settings = Settings::default();
    settings.http.access = AgentAccess::AskAll;
    let mut app = App::new(None, String::new(), settings);
    app.http.workspace = Some(json!({"collections": [], "environments": [], "globals": [
        {"key": "token", "type": "secret", "currentValue": "s3cret-value-123", "enabled": true}]}));
    app
}

#[test]
fn a_saved_example_holds_no_secret() {
    let mut app = app();
    app.http.request_tab_id = Some("draft".into());
    app.http.section_editor = text_editor::Content::with_text("{}");
    app.http.editor = text_editor::Content::with_text(
        &json!({"id": "draft", "name": "Login", "method": "GET", "url": "http://localhost/me",
            "headers": [{"key": "X-Token", "value": "{{token}}", "enabled": true}],
            "auth": {"type": "none"}, "body": {"type": "none"}})
        .to_string(),
    );
    app.http.response = Some(json!({"status": 200, "statusText": "OK",
        "bodyText": "{\"echo\":\"s3cret-value-123\"}",
        "headers": [{"key": "Set-Cookie", "value": "sid=cookie-value-456"},
            {"key": "X-Echo", "value": "s3cret-value-123"}],
        "cookies": [{"name": "sid", "value": "cookie-value-456"}]}));
    let _ = update(&mut app, Msg::Http(HttpMsg::SaveExample));
    let request: serde_json::Value = serde_json::from_str(&app.http.editor.text()).unwrap();
    let kept = request["examples"].to_string();
    assert!(kept.contains("echo"));
    assert!(!kept.contains("s3cret-value-123"));
    assert!(!kept.contains("cookie-value-456"));
}

#[test]
fn edit_first_denies_the_agents_request() {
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
    let _ = update(&mut app, Msg::HttpAgents(HttpAgentMsg::EditFirst(id)));
    assert!(!asked.join().unwrap());
    assert_eq!(app.http.request_url, "https://api.example.test/orders");
}
