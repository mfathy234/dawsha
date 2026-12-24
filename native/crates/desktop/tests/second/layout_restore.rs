//! Restoring a layout never ends a session, continues one Claude conversation per folder, and a saved layout
//! holds nothing that was typed or secret.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::layouts::LayoutMsg;
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::frame::project::Project;
use dawsha_desktop::layouts::{self, Entry};
use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::{self, Settings};

fn folder(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("dawsha-layouts-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&path).expect("temp folder");
    path.to_string_lossy().into_owned()
}

fn app(folder: &str) -> App {
    let mut settings = Settings::default();
    settings.sidebar.projects.push(Project::new(folder));
    settings.folder = Some(folder.to_string());
    let mut app = App::new(None, String::new(), settings);
    let session = SessionId(1);
    apply(
        &mut app,
        Message::Info {
            session,
            command: "cmd.exe /k claude --api-key sk-secret".into(),
        },
    );
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session,
            generation: 1,
            seq: 0,
            cols: 60,
            rows: 1,
            lines: vec!["TOKEN=typed-by-hand".into()],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    app
}

fn entry(folder: &str) -> Entry {
    Entry {
        project: String::new(),
        folder: Some(folder.to_string()),
        agent: Kind::Claude,
        session: None,
        tab: None,
    }
}

#[test]
fn restoring_never_ends_a_running_session() {
    let folder = folder("restore");
    let mut app = app(&folder);
    let entries = [entry(&folder), entry(&folder), entry(&folder)];
    let checked = layouts::check(&entries, &app.settings.sidebar.projects);
    let _ = update(
        &mut app,
        Msg::Layouts(LayoutMsg::Checked(0, "Earlier".into(), checked)),
    );
    assert_eq!(app.panes.len(), 1);
    assert!(!app.unsent.iter().any(|m| matches!(m, Message::Kill { .. })));
    let spawns = app
        .unsent
        .iter()
        .filter(|m| matches!(m, Message::Spawn { .. }))
        .count();
    // The open Claude session stands for one entry; the other two start.
    assert_eq!(spawns, 2);
}

#[test]
fn two_agents_in_one_folder_give_one_continue() {
    let folder = folder("continue");
    let checked = layouts::check(&[entry(&folder), entry(&folder)], &[]);
    let plan = layouts::plan(&checked, &[]);
    let continued = plan
        .start
        .iter()
        .filter(|start| start.args == ["--continue"])
        .count();
    assert_eq!((plan.start.len(), continued), (2, 1));
}

#[test]
fn saved_layouts_hold_no_tokens_environment_values_or_typed_text() {
    let folder = folder("saved");
    let mut app = app(&folder);
    app.panes[0].agent_session = Some("abc & del".into());
    let _ = update(&mut app, Msg::Layouts(LayoutMsg::Save));
    let _ = update(&mut app, Msg::Layouts(LayoutMsg::Name("Morning".into())));
    let _ = update(&mut app, Msg::Layouts(LayoutMsg::SubmitName));
    assert_eq!(app.settings.layouts.len(), 1);
    let saved = app.settings.layouts[0].to_string();
    for secret in ["sk-secret", "typed-by-hand", "abc & del", "--api-key"] {
        assert!(!saved.contains(secret), "{secret} was saved: {saved}");
    }
    let (read, _) = settings::parse(&settings::to_json(&app.settings));
    assert_eq!(read.layouts, app.settings.layouts);
}

#[test]
fn the_tabs_of_a_pane_are_saved_in_it_and_an_old_layout_still_reads() {
    let folder = folder("tabs");
    let shown = |agent, front| layouts::Shown {
        folder: folder.clone(),
        agent,
        session: None,
        name: String::new(),
        focused: front,
        pane: 1,
        front,
    };
    let panes = [shown(Kind::Claude, false), shown(Kind::Shell, true)];
    let saved = layouts::workspace(&panes, &[], 13.0, false);
    assert_eq!(layouts::pane_count(&saved), 1);
    let tabs: Vec<_> = layouts::entries(&saved).iter().map(|e| e.tab).collect();
    assert_eq!(tabs, [Some((0, false)), Some((0, true))]);

    let old = serde_json::json!({"panes": [
        {"projectId": "a", "tabs": [{"agent": "claude"}]},
        {"projectId": "a", "tabs": [{"agent": "shell"}]},
    ]});
    let tabs: Vec<_> = layouts::entries(&old).iter().map(|e| e.tab).collect();
    assert_eq!(tabs, [None, None]);
}
