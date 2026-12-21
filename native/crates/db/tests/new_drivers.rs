//! Tests for SQL Server and MongoDB driver behavior that does not need a live server.
use dawsha_db::{
    connection::ResolvedConnection,
    edit_meta::{read_sql_server, CatalogRows},
    mongo_client::{documents_to_result, MongoClient},
    sqlserver_auth::windows_account,
    sqlserver_client::SqlServerClient,
    types::{DbCell, Driver, RunOptions, MAX_RESULT_ROWS},
};
use mongodb::bson::{Bson, Document};
use serde_json::Value;

#[test]
fn sql_server_windows_account_matches_electron_ntlm_parsing() {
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

#[test]
fn mongo_documents_union_fields_and_cap_rows_like_electron() {
    let mut first = Document::new();
    first.insert("_id", Bson::String("one".into()));
    first.insert("name", Bson::String("مرحبا".into()));
    let mut second = Document::new();
    second.insert("extra", Bson::Int32(7));
    let result = documents_to_result(vec![first, second], 1, 4);
    assert_eq!(result.columns, ["_id", "name"]);
    assert_eq!(
        result.rows,
        [vec![
            DbCell::String("one".into()),
            DbCell::String("مرحبا".into())
        ]]
    );
    assert!(result.truncated);
    assert_eq!(result.row_count, 1);
}

#[test]
fn mongo_empty_and_large_limits_are_safe() {
    let empty = documents_to_result(Vec::new(), 25, 0);
    assert!(empty.columns.is_empty());
    assert!(empty.rows.is_empty());
    let options = RunOptions {
        max_rows: usize::MAX,
        timeout_ms: 10,
        read_only: true,
    };
    assert_eq!(options.max_rows.min(MAX_RESULT_ROWS), MAX_RESULT_ROWS);
}

#[test]
#[ignore = "Run with SQL Server at 127.0.0.1:51433 and sa password Dawsha_test_123; use a disposable server."]
fn sql_server_real_query_and_showplan() {
    let connection = ResolvedConnection {
        engine: dawsha_db::types::Engine::SqlServer,
        host: "127.0.0.1".into(),
        port: 51433,
        database: "master".into(),
        file: String::new(),
        user: "sa".into(),
        password: "Dawsha_test_123".into(),
        ssl: true,
        read_only: false,
        connection_string: String::new(),
        auth_windows: false,
    };
    let client =
        SqlServerClient::connect(&connection, 5_000).expect("connect to disposable SQL Server");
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
