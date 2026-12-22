//! Regression coverage for the native Databases layout and SQLite worker boundary.

use dawsha_db::{
    edit_apply::Change,
    sqlite_client::SqliteClient,
    types::{Driver, RunOptions},
};
use dawsha_desktop::app::Layout;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn temp_file(label: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("dawsha-db-{label}-{}.sqlite", std::process::id()));
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("could not clear the temporary database: {error}"),
    }
    path
}

fn clear_temp_file(path: &std::path::Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("temporary database could not be reset: {error}"),
    }
}

#[test]
fn databases_layout_name_is_available_and_case_insensitive() {
    assert_eq!(Layout::from_name("databases"), Some(Layout::Databases));
    assert_eq!(Layout::from_name(" Databases "), Some(Layout::Databases));
}

#[test]
fn sqlite_worker_surface_returns_bounded_arabic_rows() {
    let path = temp_file("arabic");
    clear_temp_file(&path);
    let client = SqliteClient::open(&path, false).expect("temporary sqlite file opens");
    client
        .execute_batch("CREATE TABLE items (name TEXT); INSERT INTO items VALUES ('مرحبا');")
        .expect("fixture is created");
    let result = client
        .query(
            "SELECT name FROM items",
            RunOptions {
                max_rows: 1,
                timeout_ms: 1000,
                read_only: true,
            },
        )
        .expect("read query succeeds");
    assert_eq!(result.rows[0][0].as_str(), Some("مرحبا"));
    assert!(!result.truncated);
    client.close().expect("sqlite client closes");
    drop(client);
    clear_temp_file(&path);
}

#[test]
fn sqlite_missing_read_only_file_returns_an_error() {
    let path = temp_file("missing");
    clear_temp_file(&path);
    assert!(SqliteClient::open(&path, true).is_err());
}

#[test]
fn sqlite_edit_uses_the_crate_parameterized_row_update() {
    let path = temp_file("edit");
    clear_temp_file(&path);
    let mut client = SqliteClient::open(&path, false).expect("temporary sqlite file opens");
    client.execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO items VALUES (7, 'old');").expect("fixture is created");
    let info = client
        .edit_info("items")
        .expect("edit metadata is available");
    let mut key = BTreeMap::new();
    key.insert("id".to_owned(), serde_json::json!(7));
    let mut set = BTreeMap::new();
    set.insert("name".to_owned(), serde_json::json!("مرحبا"));
    client
        .apply(&info, &[Change::Update { key, set }])
        .expect("parameterized update succeeds");
    let result = client
        .query(
            "SELECT name FROM items WHERE id = 7",
            RunOptions {
                max_rows: 1,
                timeout_ms: 1000,
                read_only: true,
            },
        )
        .expect("updated row can be read");
    assert_eq!(result.rows[0][0].as_str(), Some("مرحبا"));
    client.close().expect("sqlite client closes");
    drop(client);
    clear_temp_file(&path);
}
