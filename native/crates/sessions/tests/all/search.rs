use dawsha_agents::scan::Agent;
use dawsha_sessions::search::{fold, open, search, update_from, Filter, Limits, Source};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-search-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn said(role: &str, at: &str, text: &str) -> String {
    let message =
        serde_json::json!({ "role": role, "content": [{ "type": "text", "text": text }] });
    format!(
        "{}\n",
        serde_json::json!({ "type": role, "timestamp": at, "uuid": at, "message": message })
    )
}

fn source(path: &Path, session: &str, project: &str, agent: Agent) -> Source {
    let meta = fs::metadata(path).unwrap();
    Source {
        agent,
        session: session.into(),
        project: project.into(),
        path: path.into(),
        size: meta.len(),
        modified_at: dawsha_sessions::sample::millis(meta.modified().unwrap()),
    }
}

fn index(db: &rusqlite::Connection, sources: &[Source]) -> usize {
    let mask = |text: &str| text.replace("hunter2", "[masked]");
    update_from(
        db,
        sources,
        &HashMap::new(),
        Limits::default(),
        &mask,
        &AtomicBool::new(false),
    )
    .unwrap()
    .added
}

fn found(db: &rusqlite::Connection, words: &str, filter: &Filter) -> Vec<String> {
    search(db, words, filter, 20)
        .unwrap()
        .hits
        .into_iter()
        .map(|hit| hit.session)
        .collect()
}

#[test]
fn the_index_follows_a_log_that_grows_is_cut_and_is_deleted() {
    let dir = folder("follow");
    let log = dir.join("one.jsonl");
    let first = said("user", "2026-01-01T10:00:00Z", "add a stamp to the card");
    let tool = serde_json::json!({"type":"user","timestamp":"2026-01-01T10:00:01Z",
        "message":{"role":"user","content":[{"type":"tool_result","content":"ledger output"}]}});
    let half = r#"{"type":"assistant","timestamp":"2026-01-01T10:00:02Z","message""#;
    fs::write(&log, format!("{first}{tool}\n{half}")).unwrap();
    let db = open(&dir.join("index")).unwrap();
    let any = Filter::default();
    assert_eq!(index(&db, &[source(&log, "one", "shop", Agent::Claude)]), 1);
    assert_eq!(found(&db, "stam", &any), ["one"]);
    assert!(
        found(&db, "ledger", &any).is_empty(),
        "tool output is not kept"
    );
    // Nothing changed, so nothing is read.
    assert_eq!(index(&db, &[source(&log, "one", "shop", Agent::Claude)]), 0);

    fs::write(&log, format!("{first}{tool}\n")).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .unwrap()
        .write_all(said("assistant", "2026-01-01T10:00:03Z", "the till is locked").as_bytes())
        .unwrap();
    assert_eq!(index(&db, &[source(&log, "one", "shop", Agent::Claude)]), 1);
    assert_eq!(found(&db, "locked till", &any), ["one"]);
    assert_eq!(found(&db, "stamp", &any), ["one"]);

    fs::write(
        &log,
        said(
            "user",
            "2026-01-02T10:00:00Z",
            "print the receipt password=hunter2;",
        ),
    )
    .unwrap();
    assert_eq!(index(&db, &[source(&log, "one", "shop", Agent::Claude)]), 1);
    assert!(found(&db, "stamp", &any).is_empty(), "the old text is gone");
    assert!(
        found(&db, "hunter2", &any).is_empty(),
        "a secret is never stored"
    );
    assert_eq!(found(&db, "receipt", &any), ["one"]);

    fs::remove_file(&log).unwrap();
    index(&db, &[]);
    assert!(found(&db, "receipt", &any).is_empty());
    drop(db);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn filters_narrow_the_chats_and_each_chat_shows_once_newest_first() {
    let dir = folder("filter");
    let (a, b) = (dir.join("a.jsonl"), dir.join("b.jsonl"));
    fs::write(
        &a,
        said("user", "2026-01-01T10:00:00Z", "stamp one")
            + &said("user", "2026-01-01T11:00:00Z", "stamp two"),
    )
    .unwrap();
    let event = serde_json::json!({"type":"event_msg","timestamp":"2026-03-01T10:00:00Z",
        "payload":{"type":"agent_message","message":"a stamp expires"}});
    fs::write(&b, format!("{event}\n")).unwrap();
    let db = open(&dir.join("index")).unwrap();
    index(
        &db,
        &[
            source(&a, "a", "shop", Agent::Claude),
            source(&b, "b", "docs", Agent::Codex),
        ],
    );
    let all = search(&db, "stamp", &Filter::default(), 20).unwrap();
    assert_eq!(all.total, 2);
    assert_eq!(all.hits[0].session, "b");
    assert_eq!(all.hits[1].text, "stamp two");
    let shop = Filter {
        project: Some("shop".into()),
        ..Filter::default()
    };
    assert_eq!(found(&db, "stamp", &shop), ["a"]);
    let codex = Filter {
        agent: Some("codex".into()),
        ..Filter::default()
    };
    assert_eq!(found(&db, "stamp", &codex), ["b"]);
    assert_eq!(found(&db, "", &shop), ["a"]);
    drop(db);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn arabic_matches_with_and_without_marks_alef_forms_and_the_article() {
    let dir = folder("arabic");
    let log = dir.join("ar.jsonl");
    let text = "تمت إضافة الخَتْم إلى البطاقة";
    fs::write(&log, said("user", "2026-01-01T10:00:00Z", text)).unwrap();
    let db = open(&dir.join("index")).unwrap();
    index(&db, &[source(&log, "ar", "shop", Agent::Claude)]);
    for words in ["الختم", "ختم", "اضافه", "الى بطاقة", "إِضَافَة"] {
        assert_eq!(found(&db, words, &Filter::default()), ["ar"], "{words}");
    }
    let marked: Vec<&str> = fold::marks(text, &fold::terms("ختم بطاقه"))
        .into_iter()
        .map(|range| &text[range])
        .collect();
    assert_eq!(marked, ["خَتْم", "بطاقة"]);
    drop(db);
    fs::remove_dir_all(&dir).unwrap();
}
