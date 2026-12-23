use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::{PanelTab, SESSION_REFRESH, WORKERS_REFRESH};
use dawsha_desktop::services::Locations;
use dawsha_desktop::settings::Settings;
use std::time::Instant;

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app.locations = Locations::default();
    app
}

#[test]
fn the_panel_starts_closed_on_accounts_and_has_the_in_chat_tab() {
    let app = window();
    assert_eq!(app.panel.tab, PanelTab::Accounts);
    assert!(!app.panel.skills.busy);
    assert!(!app.panel.session.loading);
    assert_eq!(PanelTab::from_name("in this chat"), Some(PanelTab::InChat));
}

#[test]
fn the_session_tab_is_due_only_while_open_and_after_the_refresh_interval() {
    let mut app = window();
    let now = Instant::now();
    assert!(!app.panel.session_due(now), "a closed panel reads nothing");
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    let _ = update(&mut app, Msg::SessionLoaded(Ok(Vec::new())));
    assert!(
        !app.panel.session_due(Instant::now()),
        "a fresh read is kept"
    );
    let later = Instant::now() + SESSION_REFRESH;
    assert!(
        app.panel.session_due(later),
        "after the interval it reads again"
    );
}

#[test]
fn a_session_read_that_is_running_is_not_started_twice() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    assert!(app.panel.session.loading);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    assert!(app.panel.session.loading);
    assert!(app.panel.session.outputs.is_empty());
}

#[test]
fn a_finished_session_read_marks_the_tab_loaded_even_when_empty() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    let _ = update(&mut app, Msg::SessionLoaded(Ok(Vec::new())));
    assert!(app.panel.session.loaded);
    assert!(!app.panel.session.loading);
    assert!(app.panel.session.error.is_none());
}

#[test]
fn in_this_chat_is_refreshed_only_while_the_panel_is_open_on_that_tab() {
    let mut app = window();
    let now = Instant::now();
    assert!(!app.panel.inventory_due(now));
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::InChat));
    assert!(
        !app.panel.session.loading,
        "the tab reads no session outputs"
    );
    assert!(app.panel.session.inventory_loaded_at.is_some());
    assert!(!app.panel.inventory_due(Instant::now()));
    assert!(app.panel.inventory_due(Instant::now() + SESSION_REFRESH));
    let _ = update(&mut app, Msg::TogglePanel);
    assert!(!app.panel.inventory_due(Instant::now() + SESSION_REFRESH));
}

#[test]
fn worker_scan_is_due_only_on_the_visible_tab_at_electron_interval() {
    let mut app = window();
    let now = Instant::now();
    assert!(!app.panel.workers_due(now));
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::InChat));
    app.panel.session.workers_loaded_at = None;
    assert!(app.panel.workers_due(now));
    app.panel.session.workers_loading = true;
    assert!(!app.panel.workers_due(now + WORKERS_REFRESH));
    app.panel.session.workers_loading = false;
    app.panel.session.workers_loaded_at = Some(now);
    assert!(!app
        .panel
        .workers_due(now + WORKERS_REFRESH - std::time::Duration::from_millis(1)));
    assert!(app.panel.workers_due(now + WORKERS_REFRESH));
    let _ = update(&mut app, Msg::TogglePanel);
    assert!(!app.panel.workers_due(now + WORKERS_REFRESH * 2));
}

#[test]
fn inventory_refresh_is_due_only_while_in_this_chat_is_visible() {
    let mut app = window();
    let now = Instant::now();
    assert!(!app.panel.inventory_due(now));
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::InChat));
    app.panel.session.inventory_loaded_at = Some(now);
    assert!(!app
        .panel
        .inventory_due(now + SESSION_REFRESH - std::time::Duration::from_millis(1)));
    assert!(app.panel.inventory_due(now + SESSION_REFRESH));
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    assert!(!app.panel.inventory_due(now + SESSION_REFRESH * 2));
}

#[test]
fn inventory_result_updates_the_focused_session_and_tab_switch_drops_late_answers() {
    let mut app = window();
    let snapshot = dawsha_core::snapshot::Snapshot {
        session: dawsha_core::ids::SessionId(13),
        generation: 1,
        seq: 0,
        cols: 10,
        rows: 1,
        lines: vec![String::new()],
        styles: vec![],
        cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
    };
    let mut pane = dawsha_desktop::pane::Pane::new(snapshot, dawsha_desktop::pane::Kind::Claude);
    pane.agent_session = Some("session-1".into());
    pane.launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 9,
        started_at: 1,
        cwd: "C:\\work".into(),
    });
    app.panes.push(pane);
    app.panel.open = true;
    app.panel.tab = PanelTab::InChat;
    app.panel.session.inventory_generation = 4;
    let mut inventory = dawsha_agents::inventory::ChatInventory::default();
    inventory.pulls.push(dawsha_agents::inventory::PullRequest {
        url: "https://github.com/org/app/pull/2".into(),
        title: "Fix parser".into(),
        state: "merged".into(),
        last_at_ms: 100,
    });
    inventory.skills.push(dawsha_agents::inventory::SkillUse {
        name: "worktree".into(),
        uses: 2,
        path: String::new(),
        typed: false,
    });
    inventory
        .generated_files
        .push(dawsha_agents::inventory::GeneratedFile {
            path: "C:\\work\\generated.rs".into(),
            created: true,
        });
    inventory
        .failed_servers
        .push(dawsha_agents::inventory::FailedServer {
            name: "github".into(),
            error: "Connection timed out".into(),
            at_ms: 100,
        });
    inventory
        .connectors
        .push(dawsha_agents::inventory::ConnectorUse {
            name: "github".into(),
            calls: 3,
            failed: 1,
            recent: vec![dawsha_agents::inventory::ConnectorCall {
                id: "call-1".into(),
                tool: "search issues".into(),
                summary: "bug 42".into(),
                at_ms: 100,
                failed: true,
                by_helper: false,
            }],
        });
    inventory.commands.count = 2;
    inventory.commands.failed = 1;
    inventory
        .commands
        .recent
        .push(dawsha_agents::inventory::CommandRun {
            id: "cmd-window".into(),
            text: "cargo test".into(),
            description: "Run tests".into(),
            at_ms: 100,
            failed: true,
            by_helper: true,
        });
    let _ = update(
        &mut app,
        Msg::InventoryLoaded {
            generation: 4,
            agent: "claude".into(),
            session_id: "session-1".into(),
            folder: "C:\\work".into(),
            result: Ok(inventory),
        },
    );
    assert_eq!(app.panel.session.inventory.pulls.len(), 1);
    assert_eq!(app.panel.session.inventory.pulls[0].title, "Fix parser");
    assert_eq!(app.panel.session.inventory.pulls[0].state, "merged");
    assert_eq!(app.panel.session.inventory.skills[0].name, "worktree");
    assert_eq!(
        app.panel.session.inventory.generated_files[0].path,
        "C:\\work\\generated.rs"
    );
    assert!(app.panel.session.inventory.generated_files[0].created);
    assert_eq!(app.panel.session.inventory.totals().skill_uses, 2);
    assert_eq!(app.panel.session.inventory.totals().connector_calls, 3);
    assert_eq!(app.panel.session.inventory.connectors[0].failed, 1);
    assert_eq!(app.panel.session.inventory.failed_servers[0].name, "github");
    assert_eq!(
        app.panel.session.inventory.connectors[0].recent[0].tool,
        "search issues"
    );
    assert_eq!(app.panel.session.inventory.commands.count, 2);
    assert_eq!(app.panel.session.inventory.commands.failed, 1);
    assert_eq!(
        app.panel.session.inventory.commands.recent[0].text,
        "cargo test"
    );
    assert!(app.panel.session.inventory.commands.recent[0].by_helper);
    assert_eq!(app.panel.session.inventory.totals().commands, 2);

    app.panel.session.inventory_generation = 5;
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    let _ = update(
        &mut app,
        Msg::InventoryLoaded {
            generation: 5,
            agent: "claude".into(),
            session_id: "session-1".into(),
            folder: "C:\\work".into(),
            result: Ok(dawsha_agents::inventory::ChatInventory::default()),
        },
    );
    assert_eq!(app.panel.session.inventory.pulls.len(), 1);
}

#[test]
fn an_old_worker_answer_is_discarded_and_worker_rows_toggle_details() {
    let mut app = window();
    app.panel.session.workers_generation = 3;
    app.panel.session.workers_loading = true;
    let _ = update(
        &mut app,
        Msg::WorkersLoaded {
            generation: 2,
            agent: "claude".into(),
            session_id: "old-session".into(),
            folder: "C:\\old".into(),
            result: Ok(Vec::new()),
        },
    );
    assert!(app.panel.session.workers_loading);
    let _ = update(&mut app, Msg::ToggleWorker("worker-1".into()));
    assert_eq!(app.panel.session.open_worker.as_deref(), Some("worker-1"));
    let _ = update(&mut app, Msg::ToggleWorker("worker-1".into()));
    assert!(app.panel.session.open_worker.is_none());
}
