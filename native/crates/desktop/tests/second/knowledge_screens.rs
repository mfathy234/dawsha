//! Knowledge on the screens: the page's add line opens the form, a session keeps the count it started with, a project's
//! delete question names it, and the refresh counts what each project holds.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::knowledge::{Ask, KnowledgeMsg};
use dawsha_desktop::app::knowledge_started::{record, started};
use dawsha_desktop::app::notebook::{NotebookMsg, Scope, Shown};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::knowledge_settings::KnowledgeSettings;
use dawsha_desktop::knowledge_work::{self as work, Action};
use dawsha_desktop::settings::Settings;
use dawsha_knowledge::{place, Draft, Kind};
use std::collections::HashMap;

const SHOP: &str = r"C:\dawsha-test-projects\shop";

fn app() -> App {
    let settings = Settings {
        recent_folders: vec![SHOP.into()],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    let id = SessionId(1);
    let messages = [
        Message::Info {
            session: id,
            command: "claude".into(),
        },
        Message::Started {
            session: id,
            pid: 1,
            cwd: SHOP.into(),
            started_at: 7,
        },
        Message::PaneToken {
            session: id,
            token: PaneToken::new([1; 32]),
        },
        Message::Snapshot(Snapshot {
            session: id,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: vec![String::new(); 24],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    ];
    for message in messages {
        let _ = apply(&mut app, message);
    }
    app
}

fn note(app: &mut App, message: NotebookMsg) {
    let _ = update(app, Msg::Notebook(message));
}

#[test]
fn the_add_line_of_knowledge_opens_the_form_and_adds_no_task() {
    let mut app = app();
    note(&mut app, NotebookMsg::Narrow(Scope::Project(SHOP.into())));
    note(&mut app, NotebookMsg::Show(Shown::Knowledge));
    note(&mut app, NotebookMsg::Draft("Roast on Mondays".into()));
    note(&mut app, NotebookMsg::Add);
    assert!(app.knowledge.form.is_none(), "no project is read yet");
    assert_eq!(app.notebook.draft, "Roast on Mondays", "the words stay");

    let _ = update(&mut app, Msg::Knowledge(KnowledgeMsg::Show(SHOP.into())));
    note(&mut app, NotebookMsg::Add);
    let form = app.knowledge.form.as_ref().expect("the form");
    assert_eq!(
        (form.title.as_str(), form.project.as_str()),
        ("Roast on Mondays", SHOP)
    );
    assert!(app.notebook.draft.is_empty() && app.settings.home_todos.is_empty());
}

#[test]
fn a_session_keeps_its_start_count_and_the_delete_question_names_the_project() {
    let mut app = app();
    let key = app.knowledge.key_of(SHOP);
    record(&mut app);
    assert_eq!(
        started(&app, SessionId(1)),
        None,
        "nothing is known before a refresh"
    );

    app.knowledge.starts = Some(HashMap::from([(key.clone(), 3)]));
    record(&mut app);
    let pane = app.panes.first().expect("a pane");
    assert_eq!(pane.kind.agent(), Some("claude"), "the pane is an agent's");
    app.knowledge.starts = Some(HashMap::from([(key.clone(), 5)]));
    record(&mut app);
    assert_eq!(started(&app, SessionId(1)), Some(3));

    app.knowledge.counts.insert(key, 4);
    note(&mut app, NotebookMsg::ForgetFacts(SHOP.into()));
    let ask = app.knowledge.ask.clone().expect("a question");
    assert!(matches!(ask, Ask::DeleteProject { count: 4, .. }));
    assert!(ask.button().contains("4 facts") && ask.button().contains("shop"));
    let _ = update(&mut app, Msg::Knowledge(KnowledgeMsg::CancelAsk));
    assert!(app.knowledge.ask.is_none());
}

#[test]
fn a_refresh_counts_each_project_and_gives_nothing_when_it_is_off() {
    let base = std::env::temp_dir().join(format!("dawsha-know-screens-{}", std::process::id()));
    let project = base.join("shop");
    std::fs::create_dir_all(&project).expect("a folder");
    let folder = project.to_string_lossy().into_owned();
    let scope = |settings: KnowledgeSettings| work::Scope {
        folder: base.join("store"),
        project: folder.clone(),
        projects: vec![folder.clone()],
        settings,
        selected: None,
        now: 1_000,
    };
    let on = scope(KnowledgeSettings::default());
    for (title, pinned) in [
        ("Roast on Mondays", true),
        ("Card machine restarts at nine", false),
    ] {
        let done = work::run(&on, &Action::Add(Draft::new(Kind::Rule, title), pinned));
        assert_eq!(done.expect("saved").refused, None);
    }
    let key = place::place(&folder).key;
    let totals = work::refresh_all(&on).expect("a refresh");
    assert_eq!(totals.counts.get(&key), Some(&2));
    assert!(totals.starts.get(&key).is_some_and(|given| *given >= 1));

    let off = scope(KnowledgeSettings::default().with_project(&key, false));
    let totals = work::refresh_all(&off).expect("a refresh");
    assert_eq!(
        (totals.counts.get(&key), totals.starts.get(&key)),
        (Some(&2), Some(&0))
    );
    let _ = std::fs::remove_dir_all(&base);
}
