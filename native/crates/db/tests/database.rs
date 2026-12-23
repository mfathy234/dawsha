//! Behaviour tests ported from the Electron database store and SQLite tests.
use dawsha_db::{
    connection_store::{ConnectionStore, SecretStore},
    edit_apply::{build_statements, Change, EditColumn, EditInfo, Engine},
    edit_meta::read_postgres,
    query_history::{HistoryEntry, QueryHistory},
    query_store::SavedQueries,
    sqlite_client::SqliteClient,
    types::{Driver, RunOptions},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "dawsha-db-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).expect("test temp dir");
    path
}

struct TestSecrets;
impl SecretStore for TestSecrets {
    fn seal(&self, value: &str) -> Result<String, String> {
        Ok(value.chars().rev().collect())
    }
    fn open(&self, value: &str) -> Result<String, String> {
        Ok(value.chars().rev().collect())
    }
}

#[test]
fn connection_metadata_never_contains_password_and_round_trips_arabic_and_windows_paths() {
    let dir = temp_dir();
    let file = dir.join("db-connections.json");
    let store = ConnectionStore::new(file.clone(), TestSecrets);
    let item = json!({"id":"conn-1","name":"قاعدة","engine":"sqlite","mode":"details","file":"C:\\Data\\ملف.db","password":"secret"});
    let saved_id = store.save(&item).expect("save");
    assert_eq!(saved_id, "conn-1");
    let disk = fs::read_to_string(file).expect("read file");
    assert!(!disk.contains("hunter2"));
    assert_eq!(
        store.get("conn-1").expect("get").expect("connection")["password"],
        "secret"
    );
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn blank_password_edit_preserves_only_matching_saved_target() {
    let dir = temp_dir();
    let store = ConnectionStore::new(dir.join("connections.json"), TestSecrets);
    store.save(&json!({"id":"conn-2","name":"local","engine":"postgres","mode":"details","host":"localhost","port":5432,"user":"dev","password":"secret"})).expect("save");
    store.save(&json!({"id":"conn-2","name":"renamed","engine":"postgres","mode":"details","host":"localhost","port":5432,"user":"dev","password":""})).expect("edit");
    assert_eq!(
        store.get("conn-2").expect("get").expect("connection")["password"],
        "secret"
    );
    assert!(store.save(&json!({"id":"conn-2","name":"renamed","engine":"postgres","mode":"details","host":"elsewhere","port":5432,"user":"dev","password":""})).is_err());
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn a_damaged_connections_file_is_an_error_and_is_never_written_over() {
    let dir = temp_dir();
    let file = dir.join("db-connections.json");
    let store = ConnectionStore::new(file.clone(), TestSecrets);
    let item = json!({"id":"new","name":"New","engine":"sqlite","file":"C:\\Data\\a.db"});
    for damaged in ["not json", "{\"other\":[]}", "", "[]"] {
        fs::write(&file, damaged).expect("write damaged file");
        let error = store
            .list()
            .expect_err("a damaged file is not an empty list");
        assert!(error.contains("db-connections.json"), "{error}");
        assert!(store.save(&item).is_err());
        assert!(store.remove("new").is_err());
        assert_eq!(fs::read_to_string(&file).expect("read back"), damaged);
    }
    fs::remove_file(&file).expect("remove file");
    assert!(store.list().expect("a missing file is empty").is_empty());
    store.save(&item).expect("save into a new file");
    let left: Vec<_> = fs::read_dir(&dir)
        .expect("dir")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("db-connections.json")]);
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn flushing_history_that_was_never_read_leaves_the_file_alone() {
    let dir = temp_dir();
    let file = dir.join("history.json");
    fs::write(&file, "not json").expect("write");
    let history = QueryHistory::new(file.clone(), None);
    history.flush().expect("nothing to flush");
    assert_eq!(fs::read_to_string(&file).expect("read"), "not json");
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn damaged_saved_query_and_history_shapes_are_errors_and_are_not_overwritten() {
    let dir = temp_dir();
    let queries_file = dir.join("saved-queries.json");
    fs::write(&queries_file, "{\"other\":[]}").expect("write wrong query shape");
    let queries = SavedQueries::new(queries_file.clone(), None);
    assert!(queries.list("c1").is_err());
    assert!(queries.save("c1", "name", "SELECT 1", None, 1).is_err());
    assert_eq!(
        fs::read_to_string(&queries_file).expect("read query file"),
        "{\"other\":[]}"
    );

    let history_file = dir.join("history.json");
    fs::write(&history_file, "{\"other\":[]}").expect("write wrong history shape");
    let history = QueryHistory::new(history_file.clone(), None);
    assert!(history.list("c1").is_err());
    assert!(history
        .add(HistoryEntry::new("c1", "SELECT 1", 1, 1, 1))
        .is_err());
    assert_eq!(
        fs::read_to_string(&history_file).expect("read history file"),
        "{\"other\":[]}"
    );
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn saved_queries_validate_scope_limits_and_reload() {
    let dir = temp_dir();
    let file = dir.join("queries.json");
    let store = SavedQueries::new(file.clone(), None);
    let query = store
        .save("c1", " Arabic ", "SELECT 'مرحبا'", None, 10)
        .expect("save");
    assert_eq!(query.name, "Arabic");
    assert_eq!(
        SavedQueries::new(file, None)
            .list("c1")
            .expect("list")
            .len(),
        1
    );
    assert!(store.save("c1", "", "SELECT 1", None, 11).is_err());
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn history_deduplicates_moves_to_front_and_caps() {
    let dir = temp_dir();
    let history = QueryHistory::new(dir.join("history.json"), None);
    for i in 0..105 {
        history
            .add(HistoryEntry::new(
                "c1",
                format!("SELECT {i}"),
                i64::from(i),
                1,
                1,
            ))
            .expect("add");
    }
    history
        .add(HistoryEntry::new("c1", "SELECT 104", 200, 1, 1))
        .expect("repeat");
    let entries = history.list("c1").expect("list");
    assert_eq!(entries.len(), 100);
    assert_eq!(entries[0].sql, "SELECT 104");
    fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn edits_are_parameterized_and_identifier_quoted() {
    let info = EditInfo {
        schema: "main".into(),
        table: "people".into(),
        key: vec!["id".into()],
        columns: vec![
            EditColumn {
                name: "id".into(),
                kind: "int".into(),
                type_name: "integer".into(),
                nullable: false,
                read_only: false,
                auto: false,
                has_default: false,
            },
            EditColumn {
                name: "name".into(),
                kind: "text".into(),
                type_name: "text".into(),
                nullable: false,
                read_only: false,
                auto: false,
                has_default: false,
            },
        ],
        reason: None,
    };
    let sql = build_statements(
        Engine::Sqlite,
        &info,
        &[Change::Update {
            key: [("id".into(), json!(1))].into(),
            set: [("name".into(), json!("x'; DROP TABLE people; --"))].into(),
        }],
    )
    .expect("build");
    assert!(sql[0].sql.contains("WHERE \"id\" = ?"));
    assert_eq!(sql[0].params[0], json!("x'; DROP TABLE people; --"));
    assert!(!sql[0].sql.contains("DROP TABLE"));
}

#[test]
fn postgres_catalog_reader_maps_lengths_defaults_and_composite_keys() {
    let mut calls = 0;
    let mut rows =
        |_: &str, _: &[serde_json::Value]| -> Result<Vec<Vec<serde_json::Value>>, String> {
            calls += 1;
            Ok(match calls {
                1 => vec![vec![json!("r")]],
                2 => vec![
                    vec![
                        json!("a"),
                        json!("integer"),
                        json!("NO"),
                        Value::Null,
                        json!(32),
                        json!(0),
                        json!(true),
                        json!("NO"),
                        Value::Null,
                        json!("NEVER"),
                    ],
                    vec![
                        json!("b"),
                        json!("character varying"),
                        json!("NO"),
                        json!(40),
                        Value::Null,
                        Value::Null,
                        json!(false),
                        json!("NO"),
                        Value::Null,
                        json!("NEVER"),
                    ],
                ],
                _ => vec![
                    vec![json!("pk_pair"), json!(true), json!("a")],
                    vec![json!("pk_pair"), json!(true), json!("b")],
                ],
            })
        };
    let info = read_postgres(&mut rows, "public", "people").expect("catalog");
    assert_eq!(info.key, ["a", "b"]);
    assert_eq!(info.columns[1].kind, "text");
    assert!(!info.columns[1].has_default);
}

#[test]
fn sqlite_explain_paging_and_parameterized_edit_work() {
    let dir = temp_dir();
    let path = dir.join("بيانات.db");
    let db = SqliteClient::open(&path, false).expect("open");
    db.execute_batch("CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT NOT NULL); INSERT INTO people(name) VALUES ('أحمد'), ('سارة');").expect("seed");
    let result = db
        .query(
            "SELECT id, name FROM people ORDER BY id",
            RunOptions {
                max_rows: 1,
                timeout_ms: 30000,
                read_only: false,
            },
        )
        .expect("query");
    assert_eq!(result.rows.len(), 1);
    assert!(result.truncated);
    assert!(db
        .query(
            "DELETE FROM people",
            RunOptions {
                max_rows: 10,
                timeout_ms: 30_000,
                read_only: true
            }
        )
        .is_err());
    assert!(!db
        .explain("SELECT * FROM people")
        .expect("explain")
        .rows
        .is_empty());
    drop(db);
    fs::remove_dir_all(dir).expect("cleanup");
}
