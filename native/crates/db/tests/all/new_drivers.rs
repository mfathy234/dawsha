//! Tests for SQL Server and MongoDB driver behavior that does not need a live server.
use dawsha_db::{
    connection::ResolvedConnection,
    edit_meta::{read_sql_server, CatalogRows},
    mongo_client::MongoClient,
    sqlserver_auth::windows_account,
    sqlserver_client::SqlServerClient,
    types::{Driver, RunOptions},
};
use serde_json::Value;

#[test]
fn sql_server_windows_account_matches_dawsha_1_ntlm_parsing() {
    assert_eq!(
        windows_account(r"ACME\sara"),
        ("ACME".into(), "sara".into())
    );
    assert_eq!(
        windows_account("sara@acme.test"),
        ("acme.test".into(), "sara".into())
    );
    assert_eq!(windows_account("sara"), (String::new(), "sara".into()));
}

#[test]
fn sql_server_catalog_uses_bound_names_and_chooses_primary_key() {
    let mut calls = Vec::new();
    let mut fake = |sql: &str, params: &[Value]| {
        calls.push((sql.to_owned(), params.to_vec()));
        if sql.starts_with("SELECT type FROM sys.objects") {
            Ok(vec![vec![Value::String("U".into())]])
        } else if sql.starts_with("SELECT c.name") {
            Ok(vec![
                vec![
                    Value::String("id".into()),
                    Value::String("int".into()),
                    Value::Bool(false),
                    Value::Null,
                    Value::Null,
                    Value::Null,
                    Value::Bool(false),
                    Value::Bool(false),
                    Value::Bool(false),
                ],
                vec![
                    Value::String("عنوان".into()),
                    Value::String("nvarchar".into()),
                    Value::Bool(true),
                    Value::from(80),
                    Value::Null,
                    Value::Null,
                    Value::Bool(false),
                    Value::Bool(false),
                    Value::Bool(false),
                ],
            ])
        } else {
            Ok(vec![vec![
                Value::String("PK_rows".into()),
                Value::Bool(true),
                Value::String("id".into()),
            ]])
        }
    };
    let info = read_sql_server(&mut fake as &mut CatalogRows<'_>, "dbo", "rows").expect("metadata");
    assert_eq!(info.key, ["id"]);
    assert_eq!(info.columns[1].name, "عنوان");
    assert_eq!(calls.len(), 3);
    assert!(calls
        .iter()
        .all(|(_, args)| args == &[Value::String("dbo".into()), Value::String("rows".into())]));
}

fn disposable_sql_server() -> SqlServerClient {
    let connection = ResolvedConnection {
        engine: dawsha_db::types::Engine::SqlServer,
        host: "localhost".into(),
        port: 51433,
        database: "tempdb".into(),
        file: String::new(),
        user: "sa".into(),
        password: "Dawsha_test_123".into(),
        ssl: true,
        read_only: false,
        connection_string: String::new(),
        auth_windows: false,
    };
    SqlServerClient::connect(&connection, 5_000).expect("connect to disposable SQL Server")
}

#[test]
#[ignore = "Run with SQL Server at 127.0.0.1:51433 and sa password Dawsha_test_123; use a disposable server."]
fn sql_server_shows_every_type_as_the_server_writes_it() {
    let client = disposable_sql_server();
    let run = |sql: &str| {
        let options = RunOptions {
            max_rows: 10,
            timeout_ms: 5_000,
            read_only: false,
        };
        client.query(sql, options).expect(sql)
    };
    let cases = [
        ("CAST(200 AS tinyint)", "200"),
        ("CAST(-7 AS smallint)", "-7"),
        ("CAST(9007199254740993 AS bigint)", "9007199254740993"),
        ("CAST(1 AS bit)", "true"),
        ("CAST(0.1 AS real)", "0.1"),
        ("CAST(12.5 AS money)", "12.5"),
        ("CAST(-0.05 AS decimal(9,2))", "-0.05"),
        ("CAST(1234.5 AS decimal(18,4))", "1234.5000"),
        ("CAST(7 AS decimal(9,0))", "7"),
        (
            "CAST('6F9619FF-8B86-D011-B42D-00C04FC964FF' AS uniqueidentifier)",
            "6F9619FF-8B86-D011-B42D-00C04FC964FF",
        ),
        ("CAST('2026-12-26' AS date)", "2026-12-26"),
        ("CAST('23:59:58.1234567' AS time(7))", "23:59:58.1234567"),
        ("CAST('08:05:09' AS time(0))", "08:05:09"),
        (
            "CAST('2026-12-26T01:02:03.007' AS datetime)",
            "2026-12-26T01:02:03.007",
        ),
        (
            "CAST('1899-01-02T03:04:05' AS datetime)",
            "1899-01-02T03:04:05.000",
        ),
        (
            "CAST('2026-12-26T13:45:00' AS smalldatetime)",
            "2026-12-26T13:45:00",
        ),
        (
            "CAST('0001-01-01T00:00:00.5' AS datetime2(3))",
            "0001-01-01T00:00:00.500",
        ),
        (
            "CAST('2026-12-26 01:30:00 +03:00' AS datetimeoffset(0))",
            "2026-12-26T01:30:00+03:00",
        ),
        (
            "CAST('2026-12-26 23:30:00 -05:30' AS datetimeoffset(0))",
            "2026-12-26T23:30:00-05:30",
        ),
        ("N'مرحبا'", "مرحبا"),
        ("CAST('<a>1</a>' AS xml)", "<a>1</a>"),
        ("0x0102", "<binary 2 bytes>"),
    ];
    for (sql, wanted) in cases {
        let value = run(&format!("SELECT {sql}")).rows[0][0].clone();
        let shown = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        assert_eq!(shown, wanted, "{sql}");
    }
    assert!(run("SELECT CAST(NULL AS datetime)").rows[0][0].is_null());

    run("DROP TABLE IF EXISTS dbo.types_try; CREATE TABLE dbo.types_try(id uniqueidentifier PRIMARY KEY, made datetime2)");
    let empty = run("SELECT * FROM dbo.types_try");
    assert_eq!(
        empty.columns,
        ["id", "made"],
        "an empty table keeps its header"
    );
    let columns = client.columns("dbo", "types_try").expect("columns");
    assert_eq!(
        columns.iter().map(|c| c.primary).collect::<Vec<_>>(),
        [true, false]
    );
    let both = run("SELECT 1 AS a; SELECT 2 AS b");
    assert_eq!((both.columns.len(), both.rows.len()), (1, 1));
    let tables = client.tables("dbo", "types_").expect("tables");
    assert_eq!(tables.tables[0].name, "types_try");
    assert!(client
        .databases()
        .expect("databases")
        .contains(&"tempdb".to_owned()));
    assert!(client.edit_info("dbo", "types_try").expect("edit").key == ["id"]);
    run("DROP TABLE dbo.types_try");
}

#[test]
#[ignore = "Run with SQL Server at 127.0.0.1:51433 and sa password Dawsha_test_123; use a disposable server."]
fn sql_server_real_query_and_showplan() {
    let client = disposable_sql_server();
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
    assert!(!client
        .explain("SELECT 7")
        .expect("showplan")
        .rows
        .is_empty());
}

#[test]
#[ignore = "Run with MongoDB at 127.0.0.1:57017 and a disposable dawsha_test database."]
fn mongo_real_collection_preview() {
    let client = MongoClient::connect(
        "mongodb://127.0.0.1:57017/dawsha_test",
        "dawsha_test",
        5_000,
        false,
    )
    .expect("connect to disposable MongoDB");
    let result = client
        .preview("dawsha_test", "rows", 10, 5_000)
        .expect("preview");
    assert!(result.rows.len() <= 10);
}
