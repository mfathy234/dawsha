//! Importing and exporting never leaves a credential in a shared file.

use dawsha_http::{export_postman, import_curl, import_postman};
use serde_json::json;

#[test]
fn a_pasted_command_keeps_no_literal_credential() {
    let (request, secrets) = import_curl(
        "curl -H 'X-Api-Key: header-private' -u me:basic-private 'https://a.test?token=query-private'",
        true,
    )
    .expect("parsed");
    let text = request.to_string();
    for value in ["header-private", "basic-private", "query-private"] {
        assert!(!text.contains(value));
        assert!(secrets.values().any(|held| held == value));
    }
}

#[test]
fn a_postman_collection_and_its_export_hold_references_only() {
    let file = json!({"info":{"name":"Demo"},"item":[{"name":"One","request":{"method":"GET",
        "url":"https://a.test","header":[{"key":"Authorization","value":"Bearer header-private"}]}}]});
    let imported = import_postman("postman-collection", &file.to_string()).expect("imported");
    assert!(!json!(imported.collections)
        .to_string()
        .contains("header-private"));
    let mut collection = imported.collections[0].clone();
    collection["variables"] = json!([{"key":"note","value":"stored-private","enabled":true}]);
    let exported = export_postman(&collection, &["stored-private".to_owned()]);
    assert!(!exported.to_string().contains("stored-private"));
}
