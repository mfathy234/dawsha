//! Follow-up behaviour tests for discovery, saved query management, and exports.
use dawsha_db::{
    discovery::project_sqlite_files,
    export::{clipping_note, export_file_name, format_rows, plan_text, ExportFormat, ExportSource},
    sql_policy,
    types::Engine,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "dawsha-db-followups-{}-{}",
        crate::support::unique(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).expect("test folder");
    path
}

#[test]
fn exports_keep_arabic_and_quote_values_for_each_format() {
    let source = ExportSource {
        engine: Engine::Sqlite,
        schema: String::new(),
        table: Some("people".into()),
        columns: vec!["name".into(), "note".into()],
        rows: vec![vec![serde_json::json!("أحمد"), serde_json::json!("a|b\n'")]],
    };
    assert!(format_rows(ExportFormat::Csv, &source).contains("أحمد"));
    assert!(format_rows(ExportFormat::Json, &source).contains("أحمد"));
    assert!(format_rows(ExportFormat::Markdown, &source).contains("a\\|b<br>'"));
    let sql = format_rows(ExportFormat::Sql, &source);
    assert!(sql.contains("INSERT INTO \"people\""));
    assert!(sql.contains("'a|b\n'''"));
    assert_eq!(
        export_file_name("a/b: table", ExportFormat::Csv),
        "a_b_-table.csv"
    );
    assert!(clipping_note(&source.rows, true, 100).contains("first 100 rows"));
    assert_eq!(
        plan_text(&["plan".into()], &[vec![serde_json::json!("SCAN TABLE")]]),
        "SCAN TABLE"
    );
}

#[test]
fn write_kind_ignores_comments_and_finds_changes_inside_ctes() {
    assert_eq!(
        sql_policy::change_kind(Engine::Postgres, "-- note\nINSERT INTO people VALUES (1)"),
        "Insert"
    );
    assert_eq!(
        sql_policy::change_kind(
            Engine::Postgres,
            "WITH rows AS (SELECT 1) UPDATE people SET id = 2"
        ),
        "Update"
    );
}

#[test]
fn discovery_skips_symlinked_files_outside_the_project() {
    let dir = temp_dir();
    let outside = temp_dir();
    let secret = outside.join("outside.db");
    fs::write(&secret, []).expect("outside database");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&secret, dir.join("linked.db")).expect("symlink");
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file(&secret, dir.join("linked.db")).is_err() {
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(outside);
        return;
    }
    assert!(project_sqlite_files(&dir).expect("discover").is_empty());
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(outside);
}
