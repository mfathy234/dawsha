//! Redis command safety and read only editing controls.

use crate::db_support;
use dawsha_db::{
    edit_apply::{EditColumn, EditInfo},
    redis_edit::{RedisKeyInfo, RedisKind},
    types::QueryResult,
};
use dawsha_desktop::app::{App, DbConfirm, DbMsg, DbOp, DbPayload, DbResult, GridMsg, Tag};
use db_support::*;
use iced::widget::text_editor::{Action, Edit};
use serde_json::json;

#[test]
fn a_read_only_table_explains_the_lock_and_allows_changes_after_confirmation() {
    let _one = lock();
    let file = sqlite("read-only-edit", SEED);
    let mut app = new_app();
    send(&mut app, DbMsg::Load);
    add_connection(&mut app, "Locked", &file, true);
    let query_id = app.db.new_query("SELECT 99");
    let query_result = QueryResult {
        columns: vec!["value".into()],
        rows: vec![vec![json!(7)]],
        row_count: 1,
        truncated: false,
        ms: 1,
        affected: None,
        origin: None,
    };
    let query = app.db.doc_mut(query_id).expect("query tab");
    query.ran = "SELECT 99".into();
    query.result = Some(std::sync::Arc::new(query_result.clone()));
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    assert!(app.db.active_doc().is_some_and(|doc| doc.edits.is_none()));
    grid(&mut app, GridMsg::Edit(0, 1));
    assert_eq!(
        app.db.active_doc().and_then(|doc| doc.note.as_deref()),
        Some("Locked is read only. Press Read only above to allow changes.")
    );

    let grants = app.settings.db_grants.clone();
    send(&mut app, DbMsg::ReadOnly(false));
    assert!(matches!(
        app.db.confirm,
        Some(DbConfirm::AllowChanges { ref name, .. }) if name == "Locked"
    ));
    send(&mut app, DbMsg::Answer(true));
    assert!(!app.db.read_only());
    assert_eq!(app.settings.db_grants, grants);
    assert!(app.db.active_doc().is_some_and(|doc| doc.edits.is_some()));
    let query = app
        .db
        .docs
        .iter()
        .find(|doc| doc.id == query_id)
        .expect("query tab");
    assert_eq!(query.ran, "SELECT 99");
    assert_eq!(query.result.as_deref(), Some(&query_result));
    assert_eq!(query.running, None);
}

#[test]
fn redis_refusals_stop_before_a_dialog_and_writes_wait_for_confirmation() {
    let _one = lock();
    let mut app = new_app();
    app.db.connections = vec![json!({
        "id": "redis-test", "name": "Cache", "engine": "redis", "readOnly": false
    })];
    app.db.selected = "redis-test".into();
    app.db.new_query("");
    let paste = Edit::Paste(std::sync::Arc::new("KEYS *\nBLPOP queue 0".to_owned()));
    send(&mut app, DbMsg::Edit(Action::Edit(paste)));
    send(
        &mut app,
        DbMsg::Edit(Action::Move(
            iced::widget::text_editor::Motion::DocumentStart,
        )),
    );
    send(&mut app, DbMsg::Run);
    assert!(app.db.confirm.is_none());
    assert!(app
        .db
        .active_doc()
        .and_then(|doc| doc.error.as_ref())
        .is_some_and(|error| error.message.contains("stall a busy server")));

    let paste = Edit::Paste(std::sync::Arc::new("SET a b".to_owned()));
    send(&mut app, DbMsg::Edit(Action::SelectAll));
    send(&mut app, DbMsg::Edit(Action::Edit(paste)));
    send(&mut app, DbMsg::Run);
    assert!(matches!(app.db.confirm, Some(DbConfirm::Write { .. })));
    send(&mut app, DbMsg::Answer(false));
    app.db.connections[0]["readOnly"] = json!(true);
    send(&mut app, DbMsg::Run);
    assert!(app.db.confirm.is_none());
    assert!(app
        .db
        .active_doc()
        .and_then(|doc| doc.error.as_ref())
        .is_some());
}

fn hash_info() -> EditInfo {
    EditInfo {
        schema: "db0".into(),
        table: "session:42".into(),
        key: vec!["field".into(), "value".into()],
        columns: ["field", "value"]
            .into_iter()
            .map(|name| EditColumn {
                name: name.into(),
                kind: "text".into(),
                type_name: "text".into(),
                nullable: false,
                read_only: false,
                auto: false,
                has_default: false,
            })
            .collect(),
        reason: None,
    }
}

fn load_hash(app: &mut App) {
    app.db.connections = vec![json!({
        "id": "redis-hash", "name": "Cache", "engine": "redis", "readOnly": false
    })];
    app.db.selected = "redis-hash".into();
    app.db.schema = "db0".into();
    let id = app.db.open_table("session:42", false).expect("table opens");
    app.db.doc_mut(id).expect("document").running = Some(41);
    let result = QueryResult {
        columns: vec!["field".into(), "value".into()],
        rows: vec![vec![json!("theme"), json!("dark")]],
        row_count: 1,
        truncated: false,
        ms: 2,
        affected: None,
        origin: None,
    };
    send(
        app,
        DbMsg::Finished(Box::new(DbResult {
            op: DbOp::Preview {
                schema: "db0".into(),
                table: "session:42".into(),
            },
            tag: Tag {
                request: 41,
                connection: "redis-hash".into(),
                doc: Some(id),
            },
            outcome: Ok(DbPayload::KeyPreview(
                result,
                Some(hash_info()),
                RedisKeyInfo {
                    kind: RedisKind::Hash,
                    ttl_ms: None,
                    length: 1,
                },
            )),
            failed_change: None,
        })),
    );
}

#[test]
fn a_redis_hash_edit_keeps_the_loaded_field_in_its_change() {
    let _one = lock();
    let mut app = new_app();
    load_hash(&mut app);
    grid(&mut app, GridMsg::Edit(0, 0));
    assert_eq!(
        app.db.active_doc().and_then(|doc| doc.note.as_deref()),
        Some("A field's name cannot be changed here. Delete it and add a new one.")
    );
    paste(&mut app, 0, 1, "light");
    let doc = app.db.active_doc().expect("open document");
    assert!(doc.previews.iter().any(|(text, _)| text.contains("HSET")));
    let change = doc
        .edits
        .as_ref()
        .expect("editable")
        .changes(doc.rows())
        .remove(0)
        .1;
    match change {
        dawsha_db::edit_apply::Change::Update { key, set } => {
            assert_eq!(key.get("field"), Some(&json!("theme")));
            assert_eq!(key.get("value"), Some(&json!("dark")));
            assert_eq!(set.get("value"), Some(&json!("light")));
        }
        other => panic!("expected an update, got {other:?}"),
    }
}
