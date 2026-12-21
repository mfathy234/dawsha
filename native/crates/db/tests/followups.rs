//! Follow-up behaviour tests for discovery, saved query management, and exports.
use dawsha_db::{
    discovery::{
        merge_candidates, parse_container_databases, project_sqlite_files, ContainerRow, Source,
    },
    export::{clipping_note, export_file_name, format_rows, plan_text, ExportFormat, ExportSource},
    query_store::SavedQueries,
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
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).expect("test folder");
    path
}

#[test]
fn rename_saved_query_keeps_its_id_and_updates_the_connection_list() {
    let dir = temp_dir();
    let store = SavedQueries::new(dir.join("queries.json"), None);
    let original = store.save("c1", "Old", "SELECT 1", None, 1).expect("save");
    let renamed = store
        .rename("c1", &original.id, "Arabic مرحبا", 2)
        .expect("rename");
    assert_eq!(renamed.id, original.id);
    assert_eq!(store.list("c1").expect("list")[0].name, "Arabic مرحبا");
    assert!(store.rename("c2", &original.id, "Elsewhere", 3).is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn discovery_merges_ports_and_lists_only_project_sqlite_files_in_stable_order() {
    let dir = temp_dir();
    fs::create_dir_all(dir.join("src")).expect("src folder");
    fs::create_dir_all(dir.join("target")).expect("target folder");
    fs::write(dir.join("src/данные.db"), []).expect("database file");
    fs::write(dir.join("target/ignored.sqlite"), []).expect("ignored file");
    let ports = merge_candidates(&[3306, 1433, 3306], &[]);
    assert_eq!(
        ports.iter().map(|c| c.port).collect::<Vec<_>>(),
        [1433, 3306]
    );
    assert_eq!(ports[0].engine, Engine::SqlServer);
    assert_eq!(ports[0].source, Source::Local);
    let containers = parse_container_databases(&[ContainerRow {
        name: "db-postgres".into(),
        image: "postgres:16".into(),
        ports: "0.0.0.0:55432->5432/tcp".into(),
    }]);
    assert_eq!(containers[0].port, 55432);
    assert_eq!(containers[0].source, Source::Container);
    let files = project_sqlite_files(&dir).expect("discover files");
    assert_eq!(
        files,
        [dir.join("src/данные.db").canonicalize().expect("canonical")]
    );
    let _ = fs::remove_dir_all(dir);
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
        sql_policy::change_kind("-- note\nINSERT INTO people VALUES (1)"),
        "Insert"
    );
    assert_eq!(
        sql_policy::change_kind("WITH rows AS (SELECT 1) UPDATE people SET id = 2"),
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
