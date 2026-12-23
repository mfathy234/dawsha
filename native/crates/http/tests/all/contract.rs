#[test]
fn variable_description_hides_secrets_and_keeps_source_precedence() {
    let workspace = serde_json::json!({"globals":[{"key":"region","type":"default","currentValue":"eu","sharedValue":"eu","enabled":true},{"key":"apiToken","type":"secret","currentValue":"private","sharedValue":"","enabled":true}],"collections":[],"environments":[]});
    let names = vec![
        "region".to_owned(),
        "apiToken".to_owned(),
        "missing".to_owned(),
    ];
    let result = dawsha_http::describe_variables(&workspace, None, None, &names);
    assert_eq!(result[0]["value"], "eu");
    assert_eq!(result[1]["value"], serde_json::Value::Null);
    assert_eq!(result[1]["secret"], true);
    assert_eq!(result[2]["source"], "unset");
}

#[test]
fn workspace_read_write_uses_collection_json_and_request_files() {
    let root = std::env::temp_dir().join(format!("dawsha-http-{}", crate::support::unique()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp test folder");
    let value = serde_json::json!({"projectDir":null,"collections":[{"id":"c","name":"Demo","dir":"","auth":{"type":"none"},"scripts":{"preRequest":"","postResponse":""},"variables":[],"order":["r"],"folders":{},"requests":{"r":{"id":"r","name":"Get","kind":"http","method":"GET","url":"http://localhost","params":[],"pathVariables":[],"headers":[],"body":{"type":"none"},"auth":{"type":"none"},"scripts":{"preRequest":"","postResponse":""},"settings":{},"examples":[]}}}],"environments":[],"globals":[],"activeEnvironmentId":null});
    dawsha_http::save_workspace(&root, &value).expect("write workspace");
    let loaded = dawsha_http::load_workspace(&root).expect("read workspace");
    assert_eq!(
        loaded["collections"][0]["requests"]["r"]["url"],
        "http://localhost"
    );
    let _ = std::fs::remove_dir_all(root);
}
