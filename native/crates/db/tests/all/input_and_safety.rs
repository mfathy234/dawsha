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
        crate::support::unique(),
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

#[test]
fn only_a_certain_read_runs_for_an_agent_without_the_person() {
    use dawsha_db::{agent_read::runs_without_asking, types::Engine};
    for (engine, sql) in [
        (
            Engine::Sqlite,
            "SELECT c.FullName, COUNT(o.OrderId) AS n FROM Customers c LEFT JOIN Orders o ON o.CustomerId = c.CustomerId WHERE c.FullName <> 'ليلى; it''s -- fine' GROUP BY c.FullName ORDER BY n DESC LIMIT 10;",
        ),
        (
            Engine::Postgres,
            "WITH a AS (SELECT id, total::numeric AS t FROM orders)\r\nSELECT id, ROW_NUMBER() OVER (PARTITION BY id ORDER BY t) AS r, CAST(t AS decimal(10,2)) FROM a",
        ),
        (
            Engine::SqlServer,
            "SELECT TOP 5 [Customer Name], ISNULL(City, N'القاهرة') FROM dbo.Customers",
        ),
        (
            Engine::Mysql,
            "SELECT `name`, IF(total > 1.5, 'a', 'b') FROM t WHERE id IN (1, 2)",
        ),
    ] {
        assert!(runs_without_asking(engine, sql), "{sql}");
    }
    let engines = [
        Engine::Sqlite,
        Engine::Postgres,
        Engine::Mysql,
        Engine::SqlServer,
    ];
    for sql in [
        "SELECT 1 AS [x]]'] DELETE FROM dbo.Customers COMMIT --'",
        "SELECT 1 /*M! ; COMMIT; DROP TABLE t */",
        "SELECT 1 FROM (SELECT 1 AS \u{a0}) q WHERE 1 --\u{a0}; COMMIT; DROP TABLE t",
        "SELECT --\r pg_terminate_backend(pid) FROM pg_stat_activity",
        "SELECT 1 --1; DROP TABLE t",
        "SELECT 1 /* /* */ ' */ DELETE FROM t --'",
        "SELECT pg_wal_replay_pause()",
        "SELECT dblink_exec('x','y')",
        "PRAGMA database_list",
        "SELECT file FROM pragma_database_list",
        "SELECT \"pg_read_file\"('x')",
        "SELECT dbo.fn(1)",
        "SELECT * FROM t FOR SHARE",
        "SELECT * FROM t WITH (UPDLOCK)",
        "SELECT load_extension('x')",
        "SELECT 1 DROP TABLE t",
        "SELECT E'a'",
        "xp_cmdshell 'dir'",
    ] {
        for engine in engines {
            assert!(!runs_without_asking(engine, sql), "{engine:?} {sql}");
        }
    }
}

#[test]
fn a_statement_read_two_ways_asks_the_person_and_a_plain_read_does_not() {
    use dawsha_db::sql_policy::is_write_statement;
    for sql in [
        "SELECT 1 --1; DROP TABLE t",
        "SELECT 1 /* /* */ ' */ DELETE FROM t --'",
        "SELECT 1 /*M! ; DROP TABLE t */",
        "SELECT 1 AS [x]]'] DELETE FROM dbo.Customers --'",
        "SELECT 1 --\r DELETE FROM t",
        "PRAGMA user_version = 3",
    ] {
        assert!(is_write_statement(sql), "{sql:?}");
    }
    for sql in [
        "SELECT * FROM t -- the open ones\r\nWHERE a = 1",
        "SELECT [Name] FROM #held /* note */",
        "PRAGMA table_info(t)",
    ] {
        assert!(!is_write_statement(sql), "{sql:?}");
    }
}
