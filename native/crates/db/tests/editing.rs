//! Pending edits, cell parsing, the SQL preview and grid rules.

use dawsha_db::{
    edit_apply::{Change, EditColumn, EditInfo, Engine},
    edit_model::EditModel,
    edit_parse::{parse_cell, preview_statement},
    grid::{column_widths, compare_cells, visible_range},
    sql_text::{preview_sql, statement_at},
    sqlite_client::SqliteClient,
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::atomic::AtomicUsize};

fn column(name: &str, kind: &str, type_name: &str, nullable: bool) -> EditColumn {
    EditColumn {
        name: name.into(),
        kind: kind.into(),
        type_name: type_name.into(),
        nullable,
        read_only: false,
        auto: false,
        has_default: false,
    }
}

fn info() -> EditInfo {
    let mut id = column("CustomerId", "int", "integer", false);
    id.auto = true;
    EditInfo {
        schema: "main".into(),
        table: "Customers".into(),
        key: vec!["CustomerId".into()],
        columns: vec![
            id,
            column("FullName", "text", "nvarchar(120)", false),
            column("Email", "text", "nvarchar(200)", true),
            column("CreditLimit", "decimal", "decimal(10,2)", true),
        ],
        reason: None,
    }
}

fn names() -> Vec<String> {
    info().columns.iter().map(|c| c.name.clone()).collect()
}

fn rows() -> Vec<Vec<Value>> {
    vec![
        vec![
            json!(1),
            json!("Hannah Becker"),
            json!("h@x"),
            json!("10.50"),
        ],
        vec![json!(4), json!("Omar Haddad"), Value::Null, Value::Null],
    ]
}

fn model() -> EditModel {
    EditModel::new(Engine::Sqlite, info(), &names(), 2).expect("editable")
}

#[test]
fn a_bad_number_is_refused_with_what_was_typed() {
    let limit = &info().columns[3];
    let error = parse_cell(Engine::Sqlite, limit, "12,5k").expect_err("refused");
    assert_eq!(
        error,
        "CreditLimit takes a number like 12500.50. You typed \"12,5k\"."
    );
    assert!(parse_cell(Engine::Sqlite, limit, "123456789.00").is_err());
    assert_eq!(parse_cell(Engine::Sqlite, limit, " "), Ok(Value::Null));
    assert_eq!(parse_cell(Engine::Sqlite, limit, "12.5"), Ok(json!("12.5")));
    let date = column("d", "date", "date", true);
    assert!(parse_cell(Engine::Sqlite, &date, "2026-02-30").is_err());
    let stamp = column("s", "datetime", "datetime", true);
    assert_eq!(
        parse_cell(Engine::Sqlite, &stamp, "2026-12-16 09:30"),
        Ok(json!("2026-12-16 09:30:00"))
    );
    let name = &info().columns[1];
    assert!(parse_cell(Engine::Postgres, name, &"م".repeat(121)).is_err());
}

#[test]
fn pending_changes_are_counted_previewed_and_undone_by_typing_the_old_value() {
    let rows = rows();
    let mut model = model();
    model.commit(&rows, 0, 2, "new@x").expect("edit");
    model.set_null(&rows, 1, 3).expect("null");
    assert_eq!(model.count(), 1, "row 4 was already NULL");
    model.commit(&rows, 1, 1, "O'Mar").expect("edit");
    let added = model.add_row();
    assert_eq!(added, 2);
    assert_eq!(model.placeholder(added, 0), Some("(auto)"));
    model.commit(&rows, added, 1, "مريم صالح").expect("new");
    model.delete(0);
    assert_eq!(model.summary(), "1 edit, 1 new row, 1 delete");
    let previews = model.previews(&rows);
    assert_eq!(
        previews[0].0,
        "UPDATE \"Customers\" SET \"FullName\" = 'O''Mar' WHERE \"CustomerId\" = 4;"
    );
    assert_eq!(
        previews[1].0,
        "INSERT INTO \"Customers\" (\"FullName\") VALUES ('مريم صالح');"
    );
    assert_eq!(
        previews[2].0,
        "DELETE FROM \"Customers\" WHERE \"CustomerId\" = 1;"
    );
    model.commit(&rows, 1, 1, "Omar Haddad").expect("put back");
    assert_eq!(model.count(), 2);
    assert_eq!(model.label(&rows, 1), "Omar Haddad");
    assert_eq!(model.key_text(&rows, 1), "CustomerId 4");
    model.discard();
    assert_eq!(model.count(), 0);
}

#[test]
fn a_new_row_without_a_required_value_is_marked_before_saving() {
    let rows = rows();
    let mut model = model();
    let added = model.add_row();
    assert!(model.problem(&rows).expect("problem").contains("FullName"));
    assert!(model.is_failed(added));
}

#[test]
fn a_cut_value_and_a_keyless_table_cannot_be_edited() {
    let mut rows = rows();
    rows[0][1] = json!("x".repeat(dawsha_db::types::MAX_CELL_CHARS));
    assert!(model()
        .blocked(&rows, 0, 1)
        .expect("cut")
        .contains("longer"));
    let mut keyless = info();
    keyless.key.clear();
    assert!(EditModel::new(Engine::Sqlite, keyless, &names(), 2).is_err());
}

#[test]
fn preview_keeps_question_marks_inside_values_and_names() {
    let mut set = BTreeMap::new();
    set.insert("Email".to_owned(), json!("why?@x"));
    let mut key = BTreeMap::new();
    key.insert("CustomerId".to_owned(), json!(1));
    let sql =
        preview_statement(Engine::Sqlite, &info(), &Change::Update { key, set }).expect("preview");
    assert!(sql.contains("'why?@x'") && sql.ends_with("= 1;"), "{sql}");
}

#[test]
fn a_refused_save_names_the_change_and_keeps_the_table_as_it_was() {
    let path = std::env::temp_dir().join(format!("dawsha-db-mark-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut client = SqliteClient::open(&path, false).expect("open");
    client
        .execute_batch("CREATE TABLE Customers(CustomerId INTEGER PRIMARY KEY, FullName TEXT NOT NULL, Email TEXT UNIQUE, CreditLimit DECIMAL(10,2)); INSERT INTO Customers VALUES(1,'A','a@x',NULL),(4,'B','b@x',NULL);")
        .expect("seed");
    let info = client.edit_info("Customers").expect("info");
    assert_eq!(info.columns[3].type_name, "decimal(10,2)");
    let update = |id: i64, mail: &str| Change::Update {
        key: BTreeMap::from([("CustomerId".to_owned(), json!(id))]),
        set: BTreeMap::from([("Email".to_owned(), json!(mail))]),
    };
    let failed = AtomicUsize::new(0);
    let error = client
        .apply_marking(&info, &[update(1, "c@x"), update(4, "c@x")], &failed)
        .expect_err("unique");
    assert!(error.contains("UNIQUE"), "{error}");
    assert_eq!(failed.load(std::sync::atomic::Ordering::SeqCst), 2);
    drop(client);
    std::fs::remove_file(path).expect("cleanup");
}

#[test]
fn statements_are_picked_at_the_cursor_outside_quotes_and_comments() {
    let sql = "SELECT ';'; -- a ; b\nSELECT [a;b] FROM t;";
    assert_eq!(statement_at(sql, 2), "SELECT ';'");
    assert_eq!(
        statement_at(sql, sql.len()),
        "-- a ; b\nSELECT [a;b] FROM t"
    );
    assert_eq!(statement_at("", 0), "");
    assert_eq!(
        preview_sql(Engine::SqlServer, "dbo", "a]b", 100),
        "SELECT TOP 100 *\nFROM [dbo].[a]]b];\n"
    );
}

#[test]
fn grid_rules_match_the_released_grid() {
    let widths = column_widths(
        &["id".into(), "name".into()],
        &[vec![json!(1), json!("x".repeat(100))]],
        &[0, 0],
    );
    assert_eq!(widths, vec![80.0, 320.0]);
    assert!(compare_cells(&Value::Null, &json!(1)).is_gt());
    assert!(compare_cells(&json!(2), &json!(10)).is_lt());
    assert_eq!(visible_range(0.0, 300.0, 1000), (0, 17));
    assert_eq!(visible_range(3000.0, 300.0, 1000), (94, 117));
    assert_eq!(visible_range(9_000.0, 300.0, 5), (5, 5));
}

#[test]
fn whole_numbers_and_decimals_are_compared_exactly() {
    let loaded = vec![vec![
        json!(9_007_199_254_740_992_i64),
        json!("Hannah"),
        Value::Null,
        json!("0.1"),
    ]];
    let mut info = info();
    info.columns[0].auto = false;
    info.columns[3].type_name = "decimal(38,20)".into();
    let mut model = EditModel::new(Engine::Sqlite, info, &names(), 1).expect("editable");
    model.commit(&loaded, 0, 0, "009007199254740992").unwrap();
    model.commit(&loaded, 0, 3, "0.100").unwrap();
    assert_eq!(model.count(), 0, "the same numbers written another way");

    model.commit(&loaded, 0, 0, "9007199254740993").unwrap();
    model
        .commit(&loaded, 0, 3, "0.10000000000000000001")
        .unwrap();
    assert_eq!(model.summary(), "2 edits");
    let changes = model.changes(&loaded);
    let Change::Update { set, .. } = &changes[0].1 else {
        panic!("an update")
    };
    assert_eq!(set["CustomerId"], json!(9_007_199_254_740_993_i64));
    assert_eq!(set["CreditLimit"], json!("0.10000000000000000001"));
    assert!(model.previews(&loaded)[0].0.contains("9007199254740993"));
    let changes: Vec<Change> = model.changes(&loaded).into_iter().map(|c| c.1).collect();
    let statements =
        dawsha_db::edit_apply::build_statements(Engine::Sqlite, model.info(), &changes).unwrap();
    assert!(statements[0]
        .params
        .contains(&json!(9_007_199_254_740_993_i64)));
    assert!(statements[0]
        .params
        .contains(&json!("0.10000000000000000001")));
}
