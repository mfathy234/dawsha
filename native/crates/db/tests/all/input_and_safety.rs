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
    let roots = [
        PathBuf::from(if cfg!(windows) { "C:\\Data" } else { "/Data" }),
        PathBuf::from("/tmp/allowed"),
    ];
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
        if cfg!(windows) {
            "Data Source=C:\\Outside\\db.sqlite"
        } else {
            "Data Source=/Outside/db.sqlite"
        },
    );
    assert!(resolve_connection(&bad, &roots).is_err());
    bad = input(
        dawsha_db::types::Engine::Sqlite,
        true,
        if cfg!(windows) {
            "Data Source=C:\\Data\\child\\db.sqlite"
        } else {
            "Data Source=/Data/child/db.sqlite"
        },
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
            "WITH a (Name) AS (SELECT Comment FROM dbo.Orders WITH (NOLOCK)) SELECT TOP 5 [Customer Name], ISNULL(City, N'القاهرة') FROM dbo.Customers",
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
        "SELECT * FROM 'pragma_database_list'",
        "SELECT file FROM main.'pragma_database_list'",
        "SELECT * FROM mysql.servers",
        "SELECT subconninfo FROM pg_subscription",
        "SELECT physical_name FROM [sys].[master_files]",
        "SELECT ARRAY['a]'] ; DELETE FROM t --'",
    ] {
        for engine in engines {
            assert!(!runs_without_asking(engine, sql), "{engine:?} {sql}");
        }
    }
}

#[test]
fn each_engine_reads_a_hidden_write_its_own_way() {
    use dawsha_db::{sql_policy::is_write_statement, types::Engine};
    for (engine, sql) in [
        (Engine::Mysql, "SELECT 1 --1; DROP TABLE t"),
        (Engine::Mysql, "SELECT 1 $a$; DROP TABLE t; SELECT 1 $a$"),
        (Engine::Mysql, "SELECT 1 /*M! ; DROP TABLE t */"),
        (Engine::Postgres, "SELECT 1 /* /* */ ' */ DELETE FROM t --'"),
        (Engine::Postgres, "SELECT ARRAY['a]'] ; DELETE FROM t --'"),
        (
            Engine::Postgres,
            "WITH a AS (SELECT ARRAY[ARRAY[1]]), d AS (DELETE FROM t RETURNING *) SELECT * FROM d",
        ),
        (
            Engine::SqlServer,
            "SELECT 1 AS [x]]'] DELETE FROM dbo.Customers --'",
        ),
        (Engine::Sqlite, "SELECT 1 AS [x]] ; DELETE FROM t --]"),
        (Engine::SqlServer, "SELECT 1 --\r DELETE FROM t"),
        (Engine::Sqlite, "PRAGMA user_version = 3"),
    ] {
        assert!(is_write_statement(engine, sql), "{engine:?} {sql:?}");
    }
    for (engine, sql) in [
        (
            Engine::Postgres,
            "SELECT * FROM t -- the open ones\r\nWHERE a[b[1]] = 1",
        ),
        (
            Engine::SqlServer,
            "SELECT [Update], [a]]b] FROM #held /* note */",
        ),
        (Engine::Sqlite, "PRAGMA table_info(t)"),
        (Engine::Mysql, "SELECT `delete` FROM t # drop"),
    ] {
        assert!(!is_write_statement(engine, sql), "{engine:?} {sql:?}");
    }
}

#[test]
fn a_long_statement_is_broken_at_its_outer_clauses_only() {
    use dawsha_db::sql_text::in_lines;
    let one = "SELECT a, (SELECT max(x) FROM t WHERE y = 1) AS m, 'sent from here' AS s FROM orders o LEFT OUTER JOIN menu m ON m.id = o.id WHERE a = 1 GROUP BY a ORDER BY a";
    let lines = in_lines(one);
    assert_eq!(
        lines,
        "SELECT a, (SELECT max(x) FROM t WHERE y = 1) AS m, 'sent from here' AS s\nFROM orders o\nLEFT OUTER JOIN menu m ON m.id = o.id\nWHERE a = 1\nGROUP BY a\nORDER BY a"
    );
    assert_eq!(lines.replace('\n', " "), one, "only spaces changed");
    let quoted = r"SELECT * FROM t WHERE a = 'it\'s from here' AND b = 'x' ORDER BY a, b, c, d";
    assert_eq!(in_lines(quoted), quoted);
}
