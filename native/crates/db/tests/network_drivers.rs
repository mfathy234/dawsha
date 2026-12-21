//! Ignored integration checks for the PostgreSQL and MySQL worker drivers.
use dawsha_db::{
    connection::ResolvedConnection,
    mysql_client::MysqlClient,
    postgres_client::PostgresClient,
    types::{Driver, Engine, RunOptions},
};

fn connection(engine: Engine, port: u16, database: &str) -> ResolvedConnection {
    ResolvedConnection {
        engine,
        host: "127.0.0.1".into(),
        port,
        database: database.into(),
        file: String::new(),
        user: "dawsha_test".into(),
        password: "dawsha_test".into(),
        ssl: false,
        read_only: false,
        connection_string: String::new(),
        auth_windows: false,
    }
}

#[test]
#[ignore = "Run against a disposable local PostgreSQL server with the fixture account in this test."]
fn postgres_worker_runs_queries_and_explain() {
    let client = PostgresClient::connect(&connection(Engine::Postgres, 55432, "postgres"), 5_000)
        .expect("connect to disposable PostgreSQL");
    let result = client
        .query(
            "SELECT 7 AS value",
            RunOptions {
                max_rows: 1,
                timeout_ms: 5_000,
                read_only: true,
            },
        )
        .expect("query");
    assert_eq!(result.rows[0][0], 7);
    assert!(!client.explain("SELECT 7").expect("explain").rows.is_empty());
}

#[test]
#[ignore = "Run against a disposable local MySQL server with the fixture account in this test."]
fn mysql_worker_runs_queries_and_explain() {
    let client = MysqlClient::connect(&connection(Engine::Mysql, 53306, "mysql"), 5_000)
        .expect("connect to disposable MySQL");
    let result = client
        .query(
            "SELECT 7 AS value",
            RunOptions {
                max_rows: 1,
                timeout_ms: 5_000,
                read_only: true,
            },
        )
        .expect("query");
    assert_eq!(result.rows[0][0], 7);
    assert!(!client.explain("SELECT 7").expect("explain").rows.is_empty());
}
