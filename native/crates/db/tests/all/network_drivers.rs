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
    let client = MysqlClient::connect(&connection(Engine::Mysql, 53306, "dawsha_test"), 5_000)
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

/// Runs one-value queries and compares each with what the server's own tools show.
fn shows(client: &dyn Driver, cases: &[(&str, &str)]) {
    let options = RunOptions {
        max_rows: 10,
        timeout_ms: 5_000,
        read_only: true,
    };
    let mut wrong = Vec::new();
    for (sql, wanted) in cases {
        let value = match client.query(&format!("SELECT {sql}"), options) {
            Ok(result) => result.rows[0][0].clone(),
            Err(error) => error.into(),
        };
        let shown = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        if shown != *wanted {
            wrong.push(format!("{sql}: {shown:?} instead of {wanted:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "Run against a disposable local PostgreSQL server with the fixture account in this test."]
fn postgres_shows_every_type_as_the_server_writes_it() {
    let client = PostgresClient::connect(&connection(Engine::Postgres, 55432, "postgres"), 5_000)
        .expect("connect to disposable PostgreSQL");
    shows(
        &client,
        &[
            ("NULL::text", "null"),
            ("''::text", ""),
            ("'مرحبا'::varchar", "مرحبا"),
            ("'a'::\"char\"", "a"),
            ("(-7)::smallint", "-7"),
            ("9007199254740993::bigint", "9007199254740993"),
            ("0.1::real", "0.1"),
            ("(-0.05)::numeric(9,2)", "-0.05"),
            ("1234.5::numeric(18,4)", "1234.5000"),
            ("12.5::money", "12.50"),
            ("'{1,2,NULL}'::int[]", "{1,2,NULL}"),
            ("ARRAY['a b','c','']", "{\"a b\",c,\"\"}"),
            (
                "interval '1 year 2 mons 3 days 04:05:06.5'",
                "1 year 2 mons 3 days 04:05:06.5",
            ),
            ("interval '-2 hours'", "-02:00:00"),
            ("interval '0'", "00:00:00"),
            ("'10.0.0.1'::inet", "10.0.0.1"),
            ("'10.0.0.0/8'::cidr", "10.0.0.0/8"),
            ("'::1'::inet", "::1"),
            ("'08:00:2b:01:02:03'::macaddr", "08:00:2b:01:02:03"),
            ("'08:05:09.25+03'::timetz", "08:05:09.25+03:00"),
            ("'101'::bit(3)", "101"),
            ("DATE '2026-12-26'", "2026-12-26"),
            (
                "TIMESTAMP '2026-12-26 01:02:03.5'",
                "2026-12-26T01:02:03.500",
            ),
            ("'{\"a\": 1}'::jsonb", "{\"a\":1}"),
            ("42::oid", "42"),
            ("'<a>1</a>'::xml", "<a>1</a>"),
            ("'(1,2)'::point", "<point>"),
            ("'\\x0102'::bytea", "<binary 2 bytes>"),
        ],
    );
}

#[test]
#[ignore = "Run against a disposable local MySQL server with the fixture account in this test."]
fn mysql_shows_every_type_as_the_server_writes_it() {
    let client = MysqlClient::connect(&connection(Engine::Mysql, 53306, "dawsha_test"), 5_000)
        .expect("connect to disposable MySQL");
    shows(
        &client,
        &[
            ("CAST(NULL AS CHAR)", "null"),
            ("_utf8mb4'مرحبا'", "مرحبا"),
            ("_utf8mb4'abc' COLLATE utf8mb4_bin", "abc"),
            ("7", "7"),
            ("CAST(-7 AS SIGNED)", "-7"),
            (
                "CAST(18446744073709551615 AS UNSIGNED)",
                "18446744073709551615",
            ),
            ("CAST(-0.05 AS DECIMAL(9,2))", "-0.05"),
            ("0.5E0", "0.5"),
            ("CAST('2026-12-26' AS DATE)", "2026-12-26"),
            (
                "CAST('2026-12-26 01:02:03' AS DATETIME)",
                "2026-12-26 01:02:03",
            ),
            ("CAST('08:05:09' AS TIME)", "08:05:09"),
            ("CAST('{\"a\": 1}' AS JSON)", "{\"a\": 1}"),
            ("CAST('ab' AS BINARY(2))", "<binary 2 bytes>"),
        ],
    );
}

/// Makes a small table and reads it back the way the explorer and the row editor do.
macro_rules! explores {
    ($client:expr, $schema:expr, $kind:expr) => {{
        let client = $client;
        let run = |sql: &str| {
            let options = RunOptions {
                max_rows: 10,
                timeout_ms: 5_000,
                read_only: false,
            };
            client.query(sql, options).expect(sql)
        };
        run("DROP TABLE IF EXISTS types_try");
        run("CREATE TABLE types_try(id INT PRIMARY KEY, name VARCHAR(20), made DATE)");
        assert_eq!(
            run("SELECT * FROM types_try").columns,
            ["id", "name", "made"]
        );
        run("INSERT INTO types_try VALUES (1, NULL, '2026-12-26')");
        let row = run("SELECT * FROM types_try").rows[0].clone();
        assert_eq!(
            row,
            [1.into(), serde_json::Value::Null, "2026-12-26".into()]
        );
        let tables = client.tables($schema, "types_").expect("tables");
        assert_eq!(tables.tables[0].name, "types_try");
        let columns = client.columns($schema, "types_try").expect("columns");
        assert_eq!(
            (columns[0].kind.as_str(), columns[0].primary),
            ($kind, true)
        );
        assert!(!columns[1].primary && columns[1].nullable);
        assert_eq!(
            client.edit_info($schema, "types_try").expect("edit").key,
            ["id"]
        );
        run("DROP TABLE types_try");
    }};
}

#[test]
#[ignore = "Run against disposable local PostgreSQL and MySQL servers with the fixture account in this test."]
fn a_new_table_is_explored_on_both_servers() {
    let postgres = PostgresClient::connect(&connection(Engine::Postgres, 55432, "postgres"), 5_000)
        .expect("connect to disposable PostgreSQL");
    explores!(postgres, "public", "integer");
    let mysql = MysqlClient::connect(&connection(Engine::Mysql, 53306, "dawsha_test"), 5_000)
        .expect("connect to disposable MySQL");
    explores!(mysql, "dawsha_test", "int");
}
