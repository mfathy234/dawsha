use dawsha_lsp::nav_extras::{calls, locations, rename, CallDirection, ServerLocation};
use serde_json::{json, Value};

#[test]
fn location_and_link_shapes_both_become_locations() {
    let raw = json!([
        { "uri": "file:///C%3A/work/a.ts", "range": { "start": { "line": 2, "character": 4 }, "end": { "line": 2, "character": 6 } } },
        { "targetUri": "file:///C%3A/work/b.ts", "targetRange": { "start": { "line": 0, "character": 0 } }, "targetSelectionRange": { "start": { "line": 9, "character": 1 } } }
    ]);
    let found = locations(&raw);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].line, found[0].column), (3, 5));
    assert!(found[1].file.ends_with("b.ts"));
    assert_eq!((found[1].line, found[1].column), (10, 2));
}

#[test]
fn a_non_file_uri_is_kept_as_outside() {
    let found = locations(
        &json!([{ "uri": "untitled:Untitled-1", "range": { "start": { "line": 0, "character": 0 } } }]),
    );
    assert_eq!(
        found,
        vec![ServerLocation {
            file: "untitled:Untitled-1".to_string(),
            line: 1,
            column: 1,
            outside: true
        }]
    );
}

#[test]
fn a_rename_groups_edits_by_file_in_one_based_positions() {
    let raw = json!({
        "changes": { "file:///C%3A/work/a.ts": [{ "range": { "start": { "line": 0, "character": 6 }, "end": { "line": 0, "character": 7 } }, "newText": "b" }] },
        "documentChanges": [{ "textDocument": { "uri": "file:///C%3A/work/a.ts", "version": 1 }, "edits": [{ "range": { "start": { "line": 3, "character": 0 }, "end": { "line": 3, "character": 1 } }, "newText": "c" }] }]
    });
    let files = rename(&raw).expect("rename");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].edits.len(), 2);
    assert_eq!(
        (
            files[0].edits[0].line,
            files[0].edits[0].column,
            files[0].edits[0].end_column
        ),
        (1, 7, 8)
    );
    assert_eq!(files[0].edits[1].line, 4);
}

#[test]
fn file_operations_and_missing_answers_are_refused_with_a_reason() {
    let file_op = json!({ "documentChanges": [{ "kind": "rename", "oldUri": "file:///a", "newUri": "file:///b" }] });
    assert!(rename(&file_op)
        .unwrap_err()
        .contains("cannot safely apply"));
    assert!(rename(&Value::Null)
        .unwrap_err()
        .contains("did not return rename edits"));
}

#[test]
fn incoming_calls_name_the_caller_and_its_call_sites() {
    let item = json!({ "name": "target", "uri": "file:///C%3A/work/t.ts", "selectionRange": { "start": { "line": 1, "character": 0 }, "end": { "line": 1, "character": 6 } } });
    let found = calls(
        |method, _params| match method {
            "textDocument/prepareCallHierarchy" => Ok(json!([item.clone()])),
            "callHierarchy/incomingCalls" => Ok(json!([{ "from": { "name": "caller", "uri": "file:///C%3A/work/c.ts", "selectionRange": { "start": { "line": 4, "character": 2 } } }, "fromRanges": [{ "start": { "line": 5, "character": 3 } }] }])),
            _ => Ok(Value::Null),
        },
        json!({ "position": { "line": 1, "character": 1 } }),
        CallDirection::Incoming,
    )
    .expect("calls");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "caller");
    assert_eq!((found[0].symbol.line, found[0].symbol.column), (5, 3));
    assert!(found[0].symbol.file.ends_with("c.ts"));
    assert_eq!(found[0].calls[0].line, 6);
}
