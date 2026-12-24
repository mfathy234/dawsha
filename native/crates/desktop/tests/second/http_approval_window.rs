//! A waiting agent request in the window: only an armed Allow lets it through, and closing or turning access off denies it.

use dawsha_desktop::app::http::agents::{HttpAgentMsg, WindowHost, ARM_AFTER};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_http::agent::{AgentAccess, AgentHost, Approval};
use std::thread::JoinHandle;
use std::time::Duration;

fn app() -> App {
    let mut settings = Settings::default();
    settings.http.access = AgentAccess::AskAll;
    let mut app = App::new(None, String::new(), settings);
    let _ = update(&mut app, Msg::Tick);
    app
}

fn ask(app: &App) -> JoinHandle<bool> {
    let host = WindowHost {
        hub: app.http_agents.hub.clone(),
        panes: app.agents.host.clone(),
    };
    let waiting = app.http_agents.hub.waiting().len();
    let thread = std::thread::spawn(move || {
        host.approve(Approval {
            pane_id: "1".into(),
            agent: "claude".into(),
            project: "shop".into(),
            environment_id: Some("prod".into()),
            environment_name: "Production".into(),
            method: "POST".into(),
            url: "https://api.example.test/orders".into(),
            body_preview: String::new(),
            request_name: None,
        })
    });
    while app.http_agents.hub.waiting().len() == waiting {
        std::thread::sleep(Duration::from_millis(5));
    }
    thread
}

fn front(app: &mut App) -> u64 {
    let _ = update(app, Msg::Tick);
    app.http_agents.hub.front().expect("a waiting request").0.id
}

#[test]
fn allow_counts_only_once_the_prompt_has_been_up_and_only_once() {
    let mut app = app();
    let first = ask(&app);
    let id = front(&mut app);
    let _ = update(&mut app, Msg::HttpAgents(HttpAgentMsg::Allow(id)));
    assert_eq!(app.http_agents.hub.waiting().len(), 1, "allowed too early");
    std::thread::sleep(ARM_AFTER);
    let _ = update(&mut app, Msg::HttpAgents(HttpAgentMsg::Allow(id)));
    assert!(first.join().unwrap());
    assert!(app.settings.http.trusted.is_empty());
}

#[test]
fn turning_access_off_or_closing_the_pane_denies() {
    let mut app = app();
    let waiting = ask(&app);
    app.http_agents.hub.close_pane("1");
    assert!(!waiting.join().unwrap());

    let waiting = ask(&app);
    app.settings.http.access = AgentAccess::Off;
    let _ = update(&mut app, Msg::Tick);
    assert!(!waiting.join().unwrap());
}

#[test]
fn an_imported_settings_file_cannot_turn_access_on() {
    let folder = std::env::temp_dir().join(format!("dawsha-http-import-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("settings.json");
    let export = r#"{"app":"dawsha","kind":"settings-export","version":1,"data":{"http":{"agentAccess":"never-ask"}}}"#;
    std::fs::write(&file, export).unwrap();
    let mut current = Settings::default();
    current.http.access = AgentAccess::Off;
    use dawsha_desktop::settings_transfer::{apply_import, read_import};
    let preview = read_import(&file, &current).expect("the file imports without the switch");
    let merged = apply_import(&current, &preview).expect("applies");
    assert_eq!(merged.http.access, AgentAccess::Off);
    let _ = std::fs::remove_dir_all(&folder);
}
