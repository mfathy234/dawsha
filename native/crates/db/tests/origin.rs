//! Which results can be traced back to one table's rows.

use dawsha_db::{
    select::{is_single_table_select, sqlite_source},
    sqlite_client::SqliteClient,
    types::{Driver, Origin, RunOptions},
};

#[test]
fn only_a_plain_select_from_one_table_is_one_tables_rows() {
    for sql in [
        "SELECT * FROM Customers",
        "select Name from main.Customers c where id in (select 1) order by Name limit 2;",
        "SELECT \"Full Name\" FROM [Customers] AS c -- the lot",
        "SELECT upper(name) FROM customers",
    ] {
        assert!(is_single_table_select(sql), "{sql}");
    }
    for sql in [
        "SELECT * FROM a, b",
        "SELECT * FROM a JOIN b ON 1",
        "SELECT * FROM (SELECT * FROM a)",
        "SELECT * FROM a UNION SELECT * FROM b",
        "SELECT count(*) FROM a GROUP BY x",
        "SELECT DISTINCT x FROM a",
        "SELECT x FROM a FOR UPDATE",
        "WITH t AS (SELECT 1) SELECT * FROM t",
        "SELECT 1",
        "SELECT * FROM a; SELECT * FROM b",
        "SELECT * FROM generate_series(1, 2)",
    ] {
        assert!(!is_single_table_select(sql), "{sql}");
    }
}

#[test]
fn sqlite_traces_only_columns_that_are_named_as_they_are() {
    for sql in [
        "SELECT * FROM Customers",
        "SELECT c.*, Email FROM Customers c WHERE Email LIKE '%x%'",
        "select \"Email\", Customers.FullName from main.Customers;",
    ] {
        assert_eq!(sqlite_source(sql).as_deref(), Some("Customers"), "{sql}");
    }
    for sql in [
        "SELECT Email AS Name FROM Customers",
        "SELECT Email Name FROM Customers",
        "SELECT upper(Email) FROM Customers",
        "SELECT Email || 'x' FROM Customers",
        "SELECT 'x' FROM Customers",
        "SELECT null FROM Customers",
        "SELECT current_date FROM Customers",
        "SELECT o.Email FROM Customers c",
        "SELECT * FROM temp.Customers",
        "SELECT * FROM Customers, Orders",
    ] {
        assert_eq!(sqlite_source(sql), None, "{sql}");
    }
}

#[test]
fn a_sqlite_result_names_its_table() {
    let path = std::env::temp_dir().join(format!("dawsha-origin-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let client = SqliteClient::open(&path, false).expect("opens");
    client
        .execute_batch(
            "CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT); INSERT INTO t VALUES(1,'x');",
        )
        .expect("seeds");
    let options = RunOptions {
        max_rows: 10,
        timeout_ms: 2000,
        read_only: false,
    };
    let result = client.query("SELECT b, a FROM t", options).expect("reads");
    assert_eq!(
        result.origin,
        Some(Origin {
            schema: "main".into(),
            table: "t".into(),
            columns: vec![Some("b".into()), Some("a".into())],
        })
    );
    let computed = client.query("SELECT a + 1 FROM t", options).expect("reads");
    assert_eq!(computed.origin, None);
    client.close().expect("closes");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn columns_of_one_table_give_an_origin() {
    let from = |table: &str, name: &str| Some(("public".into(), table.into(), name.into()));
    let one = Origin::of(&[from("t", "a"), None, from("t", "b")]).expect("one table");
    assert_eq!(one.columns, vec![Some("a".into()), None, Some("b".into())]);
    assert_eq!(Origin::of(&[from("t", "a"), from("u", "b")]), None);
    assert_eq!(Origin::of(&[None]), None);
}
