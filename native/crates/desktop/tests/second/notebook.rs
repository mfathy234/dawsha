//! The one list of tasks and notes: old saves still load, agents see only what they may, and typing is never lost.

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::notebook::{NotebookMsg, Scope, Shown};
use dawsha_desktop::app::{apply, update, App, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::home_todos::{parse, to_value, HomeTodo};
use dawsha_desktop::settings::{self, Settings};
use iced::widget::text_editor::{Action, Edit};
use serde_json::{json, Value};
use std::sync::mpsc;

const SHOP: &str = r"C:\dawsha-test-projects\shop";
const OTHER: &str = r"C:\dawsha-test-projects\other";

#[test]
fn an_old_list_loads_and_is_saved_as_it_was() {
    let old = json!([
        { "id": "todo-1-0", "text": "Ship it", "done": true, "projectId": SHOP, "createdAt": 5 },
        { "id": "todo-2-1", "text": "مراجعة", "done": false, "projectId": null, "createdAt": 6 }
    ]);
    let items = parse(&old);
    assert_eq!(items.len(), 2);
    assert!(!items[0].note && !items[0].hidden && items[0].author.is_none());
    assert_eq!(to_value(&items), old);

    let grown = json!([{
        "id": "a", "text": "Card", "done": false, "projectId": SHOP, "createdAt": 1, "changedAt": 2,
        "kind": "note", "body": "Ten stamps\nthen a drink", "author": "Codex", "hidden": true,
        "links": [{ "session": "abc", "name": "Orchestrator", "agent": "claude" },
                  { "run": "r1", "task": "lock", "name": "Lock the card", "agent": "codex" }]
    }]);
    assert_eq!(to_value(&parse(&grown)), grown);
}

fn open_pane(app: &mut App, session: u64, command: &str, folder: &str) {
    let id = SessionId(session);
    let mut lines = vec![String::new(); 24];
    lines[0] = "ready".into();
    lines[1] = "> ".into();
    let messages = [
        Message::Info {
            session: id,
            command: command.into(),
        },
        Message::Started {
            session: id,
            pid: 1,
            cwd: folder.into(),
            started_at: 7,
        },
        Message::PaneToken {
            session: id,
            token: PaneToken::new([session as u8; 32]),
        },
        Message::Snapshot(Snapshot {
            session: id,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines,
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    ];
    for message in messages {
        let _ = apply(app, message);
    }
}

fn item(id: &str, text: &str, project: Option<&str>) -> HomeTodo {
    HomeTodo {
        id: id.into(),
        text: text.into(),
        project: project.map(str::to_string),
        ..HomeTodo::default()
    }
}

fn app() -> App {
    let settings = Settings {
        recent_folders: vec![SHOP.into(), OTHER.into()],
        home_todos: vec![
            item("mine", "My task", Some(SHOP)),
            HomeTodo {
                note: true,
                hidden: true,
                body: "SECRET body".into(),
                ..item("secret", "SECRET title", Some(SHOP))
            },
            HomeTodo {
                hidden: true,
                ..item("secret-task", "SECRET task", None)
            },
            HomeTodo {
                author: Some("Claude".into()),
                ..item("theirs", "ELSEWHERE", Some(OTHER))
            },
        ],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    open_pane(&mut app, 1, "claude", SHOP);
    app
}

fn ask(app: &mut App, args: &[&str]) -> String {
    let (sender, receiver) = mpsc::channel::<Reply>();
    let request = Request {
        args: args.iter().map(|word| word.to_string()).collect(),
        cwd: SHOP.into(),
        tty: Some(false),
        pane: Some(PaneCredential {
            id: "1".into(),
            token: PaneToken::new([1; 32]).hex(),
        }),
    };
    let _task = handle(app, request, sender);
    receiver.try_recv().expect("a reply").out
}

fn ok(reply: &str) -> bool {
    serde_json::from_str::<Value>(reply).expect("JSON")["ok"] == json!(true)
}

#[test]
fn a_hidden_item_and_another_project_never_come_through_a_tool() {
    let mut app = app();
    let before = app.settings.home_todos.clone();
    for args in [
        &["notes", "list"][..],
        &["notes", "list", "secret"],
        &["notes", "list", "theirs"],
        &["notes", "edit", "secret", r#"{"title":"x"}"#],
        &["notes", "edit", "theirs", r#"{"title":"x"}"#],
        &["notes", "check", "secret-task", "true"],
        &["notes", "check", "theirs", "true"],
        &["notes", "link", "secret", r#"{"session":"this"}"#],
        &["plan", "todos"],
        &["plan", "todo-check", "secret-task", "true"],
        &["plan", "todo-check", "theirs", "true"],
    ] {
        let reply = ask(&mut app, args);
        assert!(
            !reply.contains("SECRET") && !reply.contains("ELSEWHERE"),
            "{args:?} {reply}"
        );
    }
    assert_eq!(app.settings.home_todos, before);
    let added = ask(&mut app, &["notes", "add", r#"{"title":"New"}"#]);
    assert!(ok(&added) && !added.contains("SECRET"), "{added}");
}

#[test]
fn an_agent_in_a_worktree_shares_its_projects_list() {
    let mut app = app();
    let moved = Message::Started {
        session: SessionId(1),
        pid: 1,
        cwd: format!("{SHOP}-preset-1a2b3c4d"),
        started_at: 7,
    };
    let _ = apply(&mut app, moved);
    let reply = ask(&mut app, &["notes", "list"]);
    assert!(reply.contains("My task"), "{reply}");
}

#[test]
fn an_agent_changes_only_the_words_it_wrote_but_may_check_the_persons_task() {
    let mut app = app();
    assert!(!ok(&ask(
        &mut app,
        &["notes", "edit", "mine", r#"{"title":"Taken"}"#]
    )));
    assert!(ok(&ask(&mut app, &["notes", "check", "mine", "true"])));
    let held = &app.settings.home_todos;
    let mine = held.iter().find(|i| i.id == "mine").expect("mine");
    assert_eq!((mine.text.as_str(), mine.done), ("My task", true));

    assert!(ok(&ask(&mut app, &["notes", "add", r#"{"title":"Own"}"#])));
    let own = app.settings.home_todos[0].clone();
    assert_eq!(own.author.as_deref(), Some("Claude"));
    assert_eq!(own.project.as_deref(), Some(SHOP));
    assert!(ok(&ask(
        &mut app,
        &["notes", "edit", &own.id, r#"{"title":"Better"}"#]
    )));
    assert_eq!(app.settings.home_todos[0].text, "Better");

    app.settings.session_tools = app.settings.session_tools.with_note_tool(2, false);
    assert!(!ok(&ask(
        &mut app,
        &["notes", "edit", &own.id, r#"{"title":"Again"}"#]
    )));
}

fn press(app: &mut App, message: NotebookMsg) {
    let _ = update(app, Msg::Notebook(message));
}

#[test]
fn typing_survives_an_agents_change_and_is_written_when_the_window_closes() {
    let folder = std::env::temp_dir().join(format!("dawsha-notebook-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("temp folder");
    let file = folder.join("settings.json");
    let mut app = app();
    app.settings_file = Some(file.clone());
    press(&mut app, NotebookMsg::Open("mine".into()));
    for letter in " now".chars() {
        press(
            &mut app,
            NotebookMsg::Title(Action::Edit(Edit::Insert(letter))),
        );
    }
    let typed = app.settings.home_todos[0].text.clone();
    assert!(typed.contains("now"), "{typed}");
    assert!(!file.exists(), "typing is not written per key");

    assert!(ok(&ask(
        &mut app,
        &["notes", "add", r#"{"title":"Other"}"#]
    )));
    press(
        &mut app,
        NotebookMsg::Title(Action::Edit(Edit::Insert('!'))),
    );
    let _ = update(&mut app, Msg::Quit);

    let saved = std::fs::read_to_string(&file).expect("written");
    let (read, _) = settings::parse(&saved);
    let mine = read
        .home_todos
        .iter()
        .find(|i| i.id == "mine")
        .expect("mine");
    assert!(
        mine.text.contains("now") && mine.text.contains('!'),
        "{}",
        mine.text
    );
    assert!(read.home_todos.iter().any(|i| i.text == "Other"));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn every_added_project_is_offered_once_recently_used_first() {
    let mut settings = Settings {
        recent_folders: vec![OTHER.into()],
        ..Settings::default()
    };
    let preset = format!("{SHOP}-preset-1a2b3c4d");
    for folder in [SHOP, &OTHER.to_uppercase(), &preset] {
        settings.sidebar.add_folder(folder);
    }
    assert_eq!(settings.project_folders(), [OTHER, SHOP]);
}

#[test]
fn add_with_an_empty_box_starts_one_note_and_no_blank_task() {
    let mut app = App::new(None, String::new(), Settings::default());
    press(&mut app, NotebookMsg::Add);
    assert!(app.settings.home_todos.is_empty() && app.status.is_empty());

    press(&mut app, NotebookMsg::Show(Shown::Notes));
    press(&mut app, NotebookMsg::Add);
    press(&mut app, NotebookMsg::Add);
    let [note] = app.settings.home_todos.as_slice() else {
        panic!("one note, got {}", app.settings.home_todos.len());
    };
    assert!(note.note && note.text == "New note");
    let editing = app.notebook.editing.as_ref().expect("open");
    assert_eq!(editing.title.selection().as_deref(), Some("New note"));
}

#[test]
fn the_page_moves_to_where_the_new_item_is() {
    let mut app = app();
    press(&mut app, NotebookMsg::Narrow(Scope::Project(SHOP.into())));
    press(&mut app, NotebookMsg::DraftProject(None));
    press(&mut app, NotebookMsg::Draft("Buy beans".into()));
    press(&mut app, NotebookMsg::Add);
    assert_eq!(app.notebook.scope, Scope::General);
    assert_eq!(app.settings.home_todos[0].text, "Buy beans");
}
