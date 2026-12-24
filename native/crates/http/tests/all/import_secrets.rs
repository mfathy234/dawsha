//! Importing and exporting never leaves a credential in a shared file.

use dawsha_http::{export_postman, import_curl, import_file, import_postman};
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

fn assert_moved(format: &str, source: &str, private: &[&str]) {
    let imported = import_file(format, source).expect(format);
    let shared = json!(imported.collections).to_string();
    for value in private {
        assert!(!shared.contains(value), "{format} keeps {value}");
        assert!(
            imported
                .globals
                .iter()
                .any(|row| row["currentValue"] == *value),
            "{format} loses {value}"
        );
    }
}

#[test]
fn an_openapi_document_keeps_no_literal_credential() {
    let file = json!({"openapi":"3.0.0","paths":{"/a":{"get":{"parameters":[
        {"name":"api_key","in":"query","example":"query-private"}]}}}});
    assert_moved("openapi", &file.to_string(), &["query-private"]);
}

#[test]
fn an_http_file_keeps_no_literal_credential() {
    let file = "@password = variable-private\n### One\nPOST https://a.test?token=query-private\n\
        Cookie: sid=cookie-private\n\nclient_secret=body-private&x=1\n";
    assert_moved(
        "dothttp",
        file,
        &[
            "variable-private",
            "query-private",
            "sid=cookie-private",
            "body-private",
        ],
    );
}

#[test]
fn an_insomnia_export_keeps_no_literal_credential() {
    let file = json!({"__export_format":4,"resources":[
        {"_id":"r","parentId":null,"_type":"request","url":"https://a.test",
         "authentication":{"type":"bearer","token":"bearer-private"}},
        {"_id":"e","parentId":null,"_type":"environment","data":{"apiKey":"variable-private"}}]});
    assert_moved(
        "insomnia",
        &file.to_string(),
        &["bearer-private", "variable-private"],
    );
}

#[test]
fn a_bruno_request_keeps_no_literal_credential() {
    let file = "get {\n  url: https://a.test\n}\n\nauth:basic {\n  username: me\n  password: basic-private\n}\n";
    assert_moved("bruno", file, &["basic-private"]);
}

#[test]
fn a_har_file_keeps_no_literal_credential_even_in_names_and_examples() {
    let file = json!({"log":{"entries":[{"request":{"method":"GET",
        "url":"https://a.test?token=query-private",
        "headers":[{"name":"Cookie","value":"cookie-private"}]},
        "response":{"status":302,"headers":[
            {"name":"Location","value":"https://a.test/cb#access_token=redirect-private"}],
            "content":{"text":"{\"refresh_token\":\"example-private\"}"}}}]}});
    assert_moved(
        "har",
        &file.to_string(),
        &[
            "query-private",
            "cookie-private",
            "redirect-private",
            "example-private",
        ],
    );
}

#[test]
fn a_reference_that_goes_round_ends() {
    let file = json!({"openapi":"3.0.0",
        "components":{"schemas":{"Node":{"type":"object",
            "properties":{"next":{"$ref":"#/components/schemas/Node"}}}},
            "parameters":{"P":{"$ref":"#/components/parameters/P"}}},
        "paths":{"/a":{"$ref":"#/paths/~1a"},"/b":{"post":{
            "parameters":[{"$ref":"#/components/parameters/P"},{"$ref":"https://a.test/x.json"}],
            "requestBody":{"content":{"application/json":{
                "schema":{"$ref":"#/components/schemas/Node"}}}}}}}});
    assert!(import_file("openapi", &file.to_string()).is_ok());
}
