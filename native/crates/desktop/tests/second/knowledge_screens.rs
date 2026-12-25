//! Knowledge on the screens: the page's add line opens the form, a session keeps the count it started with, a project's
//! delete question names it, and the refresh counts what each project holds.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::knowledge::{Ask, KnowledgeMsg};
use dawsha_desktop::app::knowledge_started::{launching, record, started};
use dawsha_desktop::app::notebook::{NotebookMsg, Scope, Shown};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::knowledge_settings::KnowledgeSettings;
use dawsha_desktop::knowledge_work::{self as work, Action};
use dawsha_desktop::pane::Kind as Agent;
use dawsha_desktop::settings::Settings;
use dawsha_knowledge::{place, Draft, Kind};
use std::collections::HashMap;

const SHOP: &str = r"C:\dawsha-test-projects\shop";

fn bare() -> App {
    let settings = Settings {
        recent_folders: vec![SHOP.into()],
        ..Settings::default()
    };
    App::new(None, String::new(), settings)
}

fn open_pane(app: &mut App) {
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
        let _ = apply(app, message);
    }
}

fn note(app: &mut App, message: NotebookMsg) {
    let _ = update(app, Msg::Notebook(message));
}

#[test]
fn the_add_line_of_knowledge_keeps_its_words_and_adds_no_task() {
    let mut app = bare();
    note(&mut app, NotebookMsg::Narrow(Scope::Project(SHOP.into())));
    note(&mut app, NotebookMsg::Show(Shown::Knowledge));
    let _ = update(&mut app, Msg::Knowledge(KnowledgeMsg::Show(SHOP.into())));
    note(&mut app, NotebookMsg::Draft("Roast on Mondays".into()));
    note(&mut app, NotebookMsg::Add);
    assert!(app.knowledge.form.is_none(), "the add line opens no form");
    assert_eq!(
        app.notebook.draft, "Roast on Mondays",
        "the words stay until they are kept"
    );
    assert!(app.settings.home_todos.is_empty());
}

#[test]
fn a_session_keeps_what_its_launch_gave_and_the_delete_question_names_the_project() {
    let mut app = bare();
    let key = app.knowledge.key_of(SHOP);
    app.knowledge.starts = Some(HashMap::from([(key.clone(), vec![4, 9, 12])]));
    let file = ["--append-system-prompt-file=facts.txt".to_string()];
    launching(&mut app, Agent::Claude, SHOP, &file);
    app.knowledge.starts = Some(HashMap::from([(key.clone(), vec![4])]));
    open_pane(&mut app);
    record(&mut app);
    record(&mut app);
    let got = started(&app, SessionId(1)).map(|started| started.ids.clone());
    assert_eq!(
        got,
        Some(vec![4, 9, 12]),
        "what the launch gave, not what a later one would"
    );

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
        home: None,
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
    assert!(totals
        .starts
        .get(&key)
        .is_some_and(|given| !given.is_empty()));

    let off = scope(KnowledgeSettings::default().with_project(&key, false));
    let totals = work::refresh_all(&off).expect("a refresh");
    assert_eq!(
        (totals.counts.get(&key), totals.starts.get(&key)),
        (Some(&2), Some(&Vec::new()))
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_suggestion_names_what_it_replaces_and_a_moved_folder_deletes_nothing() {
    let base = std::env::temp_dir().join(format!("dawsha-know-replace-{}", std::process::id()));
    let project = base.join("shop");
    std::fs::create_dir_all(&project).expect("a folder");
    let folder = project.to_string_lossy().into_owned();
    let scope = work::Scope {
        folder: base.join("store"),
        project: folder.clone(),
        projects: vec![folder.clone()],
        settings: KnowledgeSettings::default(),
        selected: None,
        home: None,
        now: 1_000,
    };
    let add = Action::Add(Draft::new(Kind::Rule, "Prices are in cents"), true);
    let old = work::run(&scope, &add).expect("saved").view.rows[0].fact.id;
    let key = place::place(&folder).key;
    let draft = Draft {
        replaces: Some(old),
        ..Draft::new(Kind::Rule, "Prices are in whole riyals")
    };
    let agent = dawsha_knowledge::Source {
        agent: "codex".into(),
        pane: "1:7".into(),
        ..dawsha_knowledge::Source::person()
    };
    let plain = |text: &str| text.to_string();
    dawsha_knowledge::Store::open(&scope.folder)
        .expect("store")
        .propose(&key, &project, &draft, &agent, &plain, 1_000)
        .expect("suggested");
    let view = work::run(&scope, &Action::Read).expect("read").view;
    let waiting = view.rows.iter().find(|row| row.fact.replaces.is_some());
    let named = waiting.and_then(|row| row.replaces.as_deref());
    assert_eq!(
        named,
        Some("Prices are in cents"),
        "the card can say what keeping retires"
    );

    let moved = work::run(&scope, &Action::DeleteProject("c:/another/project".into()));
    let moved = moved.expect("answered");
    assert!(moved
        .refused
        .is_some_and(|why| why.contains("Nothing was deleted")));
    assert_eq!(moved.view.rows.len(), 2, "the facts are still there");
    let gone = work::run(&scope, &Action::DeleteProject(key)).expect("deleted");
    assert!(gone.refused.is_none() && gone.view.rows.is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

fn escape() -> Msg {
    use iced::keyboard::{self, key::Named, Key};
    let key = Key::Named(Named::Escape);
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
fn escape_closes_the_delete_question_then_the_form() {
    let mut app = bare();
    let key = app.knowledge.key_of(SHOP);
    let _ = update(&mut app, Msg::Knowledge(KnowledgeMsg::Show(SHOP.into())));
    let _ = update(&mut app, Msg::Knowledge(KnowledgeMsg::AddBlank));
    app.knowledge.counts.insert(key, 2);
    let _ = update(
        &mut app,
        Msg::Knowledge(KnowledgeMsg::AskDeleteProject(SHOP.into())),
    );
    assert!(app.knowledge.form.is_some() && app.knowledge.ask.is_some() && app.dialog_open());

    let _ = update(&mut app, escape());
    assert!(
        app.knowledge.ask.is_none() && app.knowledge.form.is_some(),
        "the question goes first"
    );
    let _ = update(&mut app, escape());
    assert!(app.knowledge.form.is_none() && !app.dialog_open());
}
