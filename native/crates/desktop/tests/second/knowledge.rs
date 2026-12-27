//! What agents can do with a project's facts: each only in its own project unless the person allows more, nothing once
//! Knowledge is off, and no import ever allows more than here. Everything is kept in a temp folder.

use dawsha_cli::{PaneCredential, Reply, Request};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::pane_token::PaneToken;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::knowledge::{Ask, KnowledgeMsg};
use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::cli::handle;
use dawsha_desktop::settings::{self, Settings};
use dawsha_desktop::settings_transfer;
use iced_runtime::futures::futures::StreamExt;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

fn drive(app: &mut App, task: iced::Task<Msg>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut queue = VecDeque::from([task]);
    while let Some(task) = queue.pop_front() {
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            continue;
        };
        while let Some(action) = runtime.block_on(stream.next()) {
            if let iced_runtime::Action::Output(message @ Msg::Knowledge(_)) = action {
                queue.push_back(app::update(app, message));
            }
        }
    }
}

fn send(app: &mut App, message: KnowledgeMsg) {
    let task = app::update(app, Msg::Knowledge(message));
    drive(app, task);
}

fn open_pane(app: &mut App, session: u64, command: &str, folder: &Path) {
    let id = SessionId(session);
    for message in [
        Message::Info {
            session: id,
            command: command.into(),
        },
        Message::Started {
            session: id,
            pid: 1,
            cwd: folder.display().to_string(),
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
            lines: vec![String::new(); 24],
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    ] {
        let _ = app::apply(app, message);
    }
}

fn call(app: &mut App, pane: u64, tool: &str, input: Value) -> Value {
    let (sender, receiver) = mpsc::channel();
    let request = Request {
        args: vec!["knowledge".into(), tool.into(), input.to_string()],
        cwd: String::new(),
        tty: Some(false),
        pane: Some(PaneCredential {
            id: pane.to_string(),
            token: PaneToken::new([pane as u8; 32]).hex(),
        }),
    };
    let task = handle(app, request, sender);
    drive(app, task);
    let reply: Reply = receiver.try_recv().expect("a reply");
    serde_json::from_str(&reply.out).expect("JSON")
}

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        // What is left of a temp folder does not fail a test.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Claude in `shop` and Codex in `blog`, two added projects.
fn two_projects(label: &str) -> (App, Temp, PathBuf, PathBuf) {
    let name = format!("dawsha-knowledge-{}-{label}", std::process::id());
    let base = Temp(std::env::temp_dir().join(name));
    let (shop, blog) = (base.0.join("shop"), base.0.join("blog"));
    for folder in [&shop, &blog] {
        std::fs::create_dir_all(folder).expect("folder");
    }
    let settings = Settings {
        recent_folders: vec![shop.display().to_string(), blog.display().to_string()],
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    app.knowledge.folder = Some(base.0.join("data"));
    open_pane(&mut app, 1, "claude", &shop);
    open_pane(&mut app, 2, "codex", &blog);
    (app, base, shop, blog)
}

fn titles(answer: &Value) -> Vec<&str> {
    let facts = answer["result"]["facts"].as_array().expect("facts");
    facts.iter().filter_map(|f| f["title"].as_str()).collect()
}

#[test]
fn another_project_is_read_only_when_allowed_and_only_what_was_kept() {
    let (mut app, _base, shop, blog) = two_projects("apart");
    let fact = json!({ "kind": "rule", "title": "Branch from main" });
    assert_eq!(call(&mut app, 1, "save", fact)["result"]["id"], "K1");
    assert!(titles(&call(&mut app, 2, "search", json!({}))).is_empty());

    let theirs = json!({ "project": "shop" });
    let refused = call(&mut app, 2, "search", theirs.clone());
    let unknown = call(&mut app, 2, "search", json!({ "project": "nothing" }));
    assert_eq!(refused, unknown);
    assert_eq!(refused["ok"], false);
    let other = json!({ "id": "K1", "as": "wrong", "note": "no" });
    assert_eq!(call(&mut app, 2, "mark", other)["ok"], false);

    let key = |folder: &Path| app.knowledge.key_of(&folder.display().to_string());
    let (owner, reader) = (key(&shop), key(&blog));
    send(
        &mut app,
        KnowledgeMsg::Reader {
            owner,
            reader,
            allowed: true,
        },
    );
    assert!(titles(&call(&mut app, 2, "search", theirs.clone())).is_empty());
    send(&mut app, KnowledgeMsg::Show(shop.display().to_string()));
    send(&mut app, KnowledgeMsg::Keep(1));
    let seen = call(&mut app, 2, "search", theirs);
    assert_eq!(titles(&seen), ["Branch from main"]);
}

#[test]
fn switched_off_refuses_every_call_and_keeps_the_facts_until_a_named_delete() {
    let (mut app, _base, shop, _blog) = two_projects("off");
    let folder = shop.display().to_string();
    send(&mut app, KnowledgeMsg::Show(folder.clone()));
    send(&mut app, KnowledgeMsg::AddBlank);
    send(&mut app, KnowledgeMsg::FormTitle("Branch from main".into()));
    send(&mut app, KnowledgeMsg::FormSave);
    assert!(app.knowledge.form.is_none());

    send(&mut app, KnowledgeMsg::Enabled(folder.clone(), false));
    let fact = json!({ "kind": "rule", "title": "Something else" });
    for (tool, input) in [("save", fact), ("search", json!({}))] {
        let answer = call(&mut app, 1, tool, input);
        assert!(answer["error"]["message"]
            .as_str()
            .is_some_and(|said| said.contains("off for this project")));
    }
    send(&mut app, KnowledgeMsg::Enabled(folder.clone(), true));
    let kept = call(&mut app, 1, "search", json!({}));
    assert_eq!(titles(&kept), ["Branch from main"]);

    send(&mut app, KnowledgeMsg::AskDeleteProject(folder));
    let asked = app.knowledge.ask.as_ref().map(Ask::button);
    assert_eq!(asked.as_deref(), Some("Delete all 1 fact of shop"));
    send(&mut app, KnowledgeMsg::CancelAsk);
    send(&mut app, KnowledgeMsg::Confirm);
    let still = call(&mut app, 1, "search", json!({}));
    assert_eq!(titles(&still), ["Branch from main"]);
}

#[test]
fn a_home_folder_or_a_drive_is_no_project_and_learn_never_adds_to_typed_text() {
    let (mut app, base, shop, blog) = two_projects("wide");
    app.knowledge.home = Some(shop.join("me"));
    let fact = json!({ "kind": "rule", "title": "Branch from main" });
    let refused = call(&mut app, 1, "save", fact.clone());
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(call(&mut app, 2, "save", fact)["ok"], true);
    for wide in [base.0.clone(), shop.clone(), PathBuf::from("C:\\")] {
        send(&mut app, KnowledgeMsg::Show(wide.display().to_string()));
        let said = app.knowledge.error.as_deref().unwrap_or_default();
        assert!(said.contains("not a project"), "{}", wide.display());
    }
    send(&mut app, KnowledgeMsg::Show(blog.display().to_string()));
    assert_eq!(app.knowledge.error, None);

    app.pr_watch.typed.insert(SessionId(1));
    send(&mut app, KnowledgeMsg::Learn(1));
    assert_eq!(app.status, "Send or clear what you typed first");
}

#[test]
fn the_switches_survive_a_save_and_a_load_and_are_never_exported() {
    let mut mine = Settings::default();
    mine.session_tools = mine.session_tools.with_knowledge_tool(1, false);
    mine.knowledge = mine
        .knowledge
        .with_project("c:/a", false)
        .with_reader("c:/b", "c:/c", true);
    mine.knowledge.codex = false;
    mine.knowledge.give_at_start = false;
    mine.knowledge.per_session = 30;
    let loaded = settings::parse(&settings::to_json(&mine)).0;
    assert_eq!(loaded.knowledge, mine.knowledge);
    assert_eq!(loaded.session_tools, mine.session_tools);

    let name = format!("dawsha-knowledge-export-{}.json", std::process::id());
    let file = Temp(std::env::temp_dir().join(name));
    let written = settings_transfer::export_to(&file.0, &mine).expect("exported");
    let text = std::fs::read_to_string(written).expect("read");
    assert!(!text.contains("c:/"), "{text}");
    let _ = std::fs::remove_file(&file.0);
}

#[test]
fn a_repository_made_or_rewritten_by_an_agent_moves_no_running_session() {
    let (mut app, base, shop, _blog) = two_projects("moved");
    let fact = json!({ "kind": "rule", "title": "Branch from main" });
    assert_eq!(call(&mut app, 1, "save", fact)["result"]["id"], "K1");

    std::fs::create_dir_all(base.0.join(".git")).expect("a repository above");
    let found = call(&mut app, 1, "search", json!({}));
    assert_eq!(titles(&found), ["Branch from main"], "{found}");

    let shop_key = shop.display().to_string().replace('\\', "/").to_lowercase();
    app.settings.knowledge = app.settings.knowledge.with_project(&shop_key, false);
    let inner = shop.join("sub");
    std::fs::create_dir_all(inner.join(".git")).expect("a repository inside");
    open_pane(&mut app, 3, "claude", &inner);
    assert_eq!(call(&mut app, 3, "search", json!({}))["ok"], false);
}

#[test]
fn a_question_about_one_project_never_empties_the_bin_of_another() {
    let (mut app, _base, shop, blog) = two_projects("bins");
    let removed = |app: &mut App, folder: &Path, title: &str| {
        send(app, KnowledgeMsg::Show(folder.display().to_string()));
        send(app, KnowledgeMsg::AddBlank);
        send(app, KnowledgeMsg::FormTitle(title.into()));
        send(app, KnowledgeMsg::FormSave);
        let id = app.knowledge.view.as_ref().expect("read").rows[0].fact.id;
        send(app, KnowledgeMsg::AskRemove(id));
        send(app, KnowledgeMsg::Confirm);
    };
    removed(&mut app, &blog, "Blog posts are drafts");
    removed(&mut app, &shop, "Branch from main");

    send(&mut app, KnowledgeMsg::AskEmptyBin);
    send(&mut app, KnowledgeMsg::AddBlank);
    send(
        &mut app,
        KnowledgeMsg::FormProject(blog.display().to_string()),
    );
    send(&mut app, KnowledgeMsg::FormTitle("Posts are short".into()));
    send(&mut app, KnowledgeMsg::FormSave);
    assert_eq!(app.knowledge.ask, None);
    send(&mut app, KnowledgeMsg::Confirm);
    assert_eq!(app.knowledge.view.as_ref().expect("read").bin.len(), 1);
}

#[test]
fn an_import_never_changes_who_may_read_or_what_is_on() {
    let name = format!("dawsha-knowledge-import-{}.json", std::process::id());
    let file = Temp(std::env::temp_dir().join(name));
    let wider = json!({
        "app": "dawsha", "kind": "settings-export", "version": 1,
        "data": {
            "knowledge": { "off": [], "readers": { "c:/a": ["c:/b"] }, "claude": true },
            "sessionAgentTools": { "plan": true, "checks": true, "knowledgeOff": [] },
        }
    });
    std::fs::write(&file.0, wider.to_string()).expect("file");
    let mut mine = Settings::default();
    mine.knowledge.off = vec!["c:/a".into()];
    mine.knowledge.claude = false;
    mine.session_tools = mine.session_tools.with_knowledge_tool(1, false);
    let read = dawsha_desktop::settings_transfer::read_import(&file.0, &mine).expect("read");
    assert_eq!(read.settings.knowledge, mine.knowledge);
    assert_eq!(read.settings.session_tools, mine.session_tools);
    let _ = std::fs::remove_file(&file.0);
}
