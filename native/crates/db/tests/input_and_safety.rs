//! Tests for connection validation, Explain safety, and SQLite cancellation.
use dawsha_db::{
    connection::{parse_connection_string, resolve_connection, ConnectionInput},
    sql_policy::explain_sql,
    sqlite_client::SqliteClient,
    types::{Driver, RunOptions},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "dawsha-db-safety-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).expect("test temp dir");
    path
}

fn input(
    engine: dawsha_db::types::Engine,
    mode_string: bool,
    connection_string: &str,
) -> ConnectionInput {
    ConnectionInput {
        name: "قاعدة البيانات".into(),
        engine,
        mode_string,
        host: String::new(),
        port: 0,
        database: String::new(),
        file: String::new(),
        user: String::new(),
        password: String::new(),
        ssl: false,
        read_only: true,
        connection_string: connection_string.into(),
        auth_windows: false,
    }
}

#[test]
fn parses_engine_connection_string_forms_without_losing_unicode_or_windows_paths() {
    let pg = parse_connection_string(
        dawsha_db::types::Engine::Postgres,
        "postgresql://user:p%40ss@[::1]:5433/قاعدة?sslmode=require",
    )
    .expect("postgres URL");
    assert_eq!(pg.host, "::1");
    assert_eq!(pg.port, 5433);
    assert_eq!(pg.password, "p@ss");
    assert_eq!(pg.database, "قاعدة");
    assert!(pg.ssl);

    let sql = parse_connection_string(dawsha_db::types::Engine::SqlServer, "Server=tcp:db.local,1444;Initial Catalog=store;UID=DOMAIN\\user;PWD=secret;Trusted_Connection=True").expect("SQL Server pairs");
    assert_eq!(sql.host, "db.local");
    assert_eq!(sql.port, 1444);
    assert!(sql.auth_windows);

    let mysql = parse_connection_string(
        dawsha_db::types::Engine::Mysql,
        "mysql://alice:pw@db.local/shop?ssl=true",
    )
    .expect("MySQL URL");
    assert_eq!(mysql.database, "shop");
    assert!(mysql.ssl);

    let mongo = parse_connection_string(
        dawsha_db::types::Engine::MongoDb,
        "mongodb+srv://alice:pw@cluster.local/catalog",
    )
    .expect("Mongo URL");
    assert!(mongo.ssl);
    assert_eq!(mongo.database, "catalog");

    let sqlite = parse_connection_string(
        dawsha_db::types::Engine::Sqlite,
        "Data Source=C:\\Data\\قاعدة.db",
    )
    .expect("SQLite path");
    assert_eq!(sqlite.file, "C:\\Data\\قاعدة.db");
}

#[test]
fn decodes_arabic_connection_names_and_formats_server_transaction_errors() {
    let parsed = parse_connection_string(
        dawsha_db::types::Engine::Postgres,
        "postgres://localhost/%D9%82%D8%A7%D8%B9%D8%AF%D8%A9",
    )
    .expect("Arabic database name");
    assert_eq!(parsed.database, "قاعدة");
    assert_eq!(
        dawsha_db::edit_apply::server_message(
            dawsha_db::edit_apply::Engine::SqlServer,
            "Duplicate key",
            None,
            Some(2627),
            Some(14),
            Some(1),
            None,
        ),
        "Msg 2627, Level 14, State 1: Duplicate key"
    );
}

#[test]
fn resolves_server_defaults_and_rejects_invalid_or_outside_sqlite_paths() {
    let roots = [PathBuf::from("C:\\Data"), PathBuf::from("/tmp/allowed")];
    let parsed = resolve_connection(
        &input(
            dawsha_db::types::Engine::Postgres,
            true,
            "postgres://localhost/store",
        ),
        &roots,
    )
    .expect("valid postgres");
    assert_eq!(parsed.port, 5432);

    let mut bad = input(
        dawsha_db::types::Engine::Postgres,
        true,
        "postgres://localhost/",
    );
    assert!(resolve_connection(&bad, &roots).is_err());
    bad = input(
        dawsha_db::types::Engine::Mysql,
        true,
        "mysql://localhost:70000/store",
    );
    assert!(resolve_connection(&bad, &roots).is_err());
    bad = input(
        dawsha_db::types::Engine::Sqlite,
        true,
        "Data Source=C:\\Outside\\db.sqlite",
    );
    assert!(resolve_connection(&bad, &roots).is_err());
    bad = input(
        dawsha_db::types::Engine::Sqlite,
        true,
        "Data Source=C:\\Data\\child\\db.sqlite",
    );
    assert!(resolve_connection(&bad, &roots).is_ok());
}

#[test]
fn explain_only_rewrites_one_select_and_refuses_hidden_or_multiple_writes() {
    assert_eq!(
        explain_sql(dawsha_db::types::Engine::Sqlite, "SELECT ';' FROM t;"),
        Ok("EXPLAIN QUERY PLAN SELECT ';' FROM t".into())
    );
    for sql in [
        "DELETE FROM t",
        "SELECT 1; DROP TABLE t",
        "WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x",
        "SELECT * INTO copy FROM t",
        "PRAGMA table_info(t)",
        "EXPLAIN SELECT 1",
        "SELECT 1; SELECT 2",
    ] {
        assert!(
            explain_sql(dawsha_db::types::Engine::Sqlite, sql).is_err(),
            "accepted {sql}"
        );
    }
    assert!(explain_sql(dawsha_db::types::Engine::MongoDb, "SELECT 1").is_err());
}

#[test]
fn sqlite_query_timeout_interrupts_work_and_cancel_interrupts_running_query() {
    let dir = temp_dir();
    let db = SqliteClient::open(&dir.join("local.db"), false).expect("open");
    let timed = db.query("WITH RECURSIVE n(x) AS (VALUES(0) UNION ALL SELECT x+1 FROM n WHERE x < 100000000) SELECT sum(x) FROM n", RunOptions { max_rows: 10, timeout_ms: 5, read_only: false });
    assert!(timed.is_err());

    std::thread::scope(|scope| {
        let worker = scope.spawn(|| db.query("WITH RECURSIVE n(x) AS (VALUES(0) UNION ALL SELECT x+1 FROM n WHERE x < 100000000) SELECT sum(x) FROM n", RunOptions { max_rows: 10, timeout_ms: 30_000, read_only: false }));
        std::thread::sleep(Duration::from_millis(5));
        db.cancel();
        assert!(worker.join().expect("query thread").is_err());
    });
    drop(db);
    fs::remove_dir_all(dir).expect("cleanup");
}
