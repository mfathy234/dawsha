use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::services::Locations;
use dawsha_desktop::settings::Settings;

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app.locations = Locations::default();
    app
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
            result: Ok(inventory.into()),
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
            result: Ok(dawsha_agents::inventory::ChatInventory::default().into()),
        },
    );
    assert_eq!(app.panel.session.inventory.pulls.len(), 1);
}

fn claude_pane(session: u64, conversation: &str) -> dawsha_desktop::pane::Pane {
    let snapshot = dawsha_core::snapshot::Snapshot {
        session: dawsha_core::ids::SessionId(session),
        generation: 1,
        seq: 0,
        cols: 10,
        rows: 1,
        lines: vec![String::new()],
        styles: vec![],
        cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
    };
    let mut pane = dawsha_desktop::pane::Pane::new(snapshot, dawsha_desktop::pane::Kind::Claude);
    pane.agent_session = Some(conversation.into());
    pane
}

#[test]
fn a_press_in_another_pane_takes_the_last_sessions_chat_off_the_panel() {
    let mut app = window();
    app.panes.push(claude_pane(1, "one"));
    app.panes.push(claude_pane(2, "two"));
    let _ = update(&mut app, Msg::Tick);
    let pull = dawsha_agents::inventory::PullRequest {
        url: "https://github.com/org/app/pull/2".into(),
        title: "Fix parser".into(),
        state: "merged".into(),
        last_at_ms: 100,
    };
    app.panel.session.inventory.pulls.push(pull);
    let _ = update(&mut app, Msg::Press(1));
    assert_eq!(app.focused, 1);
    assert!(app.panel.session.inventory.pulls.is_empty());

    // An answer that was still on its way for the pane left behind changes nothing.
    let generation = app.panel.session.inventory_generation;
    let _ = update(
        &mut app,
        Msg::InventoryLoaded {
            generation,
            agent: "claude".into(),
            session_id: "one".into(),
            folder: "C:\\work".into(),
            result: Err("late".into()),
        },
    );
    assert_eq!(app.panel.session.inventory_error, None);
}

#[test]
fn every_session_keeps_the_tab_it_was_left_on() {
    use dawsha_desktop::app::sessions::SessionsMsg;
    use dawsha_desktop::sessions_prefs::SideTab;
    let mut app = window();
    app.panes.push(claude_pane(1, "one"));
    app.panes.push(claude_pane(2, "two"));
    let pick = |app: &mut App, tab| drop(update(app, Msg::Sessions(SessionsMsg::Tab(tab))));
    pick(&mut app, SideTab::Checks);
    drop(update(&mut app, Msg::Focus(1)));
    assert_eq!(app.side_tab(), SideTab::InChat, "it was never moved here");
    pick(&mut app, SideTab::Http);
    drop(update(&mut app, Msg::Focus(0)));
    assert_eq!(app.side_tab(), SideTab::Checks);
    drop(update(&mut app, Msg::Focus(1)));
    assert_eq!(app.side_tab(), SideTab::Http);
}
