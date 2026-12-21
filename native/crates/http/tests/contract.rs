use dawsha_http::{cookies_for, replace_variables, slug, workspace_root};

#[test]
fn electron_compatible_paths_slug_and_variable_substitution() {
    assert!(slug("Café / API", "req-1").starts_with("cafe-api-"));
    assert!(workspace_root(Some(r"C:\work\demo")).ends_with(r".dawsha\http"));
    assert_eq!(
        replace_variables("????? {{ name }} {{absent}}", &[("name", "??")]),
        "????? ?? {{absent}}"
    );
}

#[test]
fn missing_json_uses_fallback_and_collection_order_detects_cycles() {
    let root = std::env::temp_dir().join(format!("dawsha-http-missing-{}", std::process::id()));
    let missing: serde_json::Value =
        dawsha_http::read_json(&root.join("none.json"), serde_json::json!([]))
            .expect("missing files use fallback");
    assert_eq!(missing, serde_json::json!([]));
    let collection = serde_json::json!({"order":["folder"],"requests":{},"folders":{"folder":{"order":["folder"]}}});
    assert!(dawsha_http::ordered_requests(&collection, None).is_err());
    assert!(dawsha_http::validate_request("GET", "not a url").is_err());
}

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
fn cookie_domain_and_path_are_scoped() {
    let cookies = vec![dawsha_http::Cookie {
        name: "sid".into(),
        value: "x".into(),
        domain: ".example.com".into(),
        path: "/api".into(),
        secure: false,
        http_only: true,
        expires: None,
    }];
    assert_eq!(
        cookies_for("http://a.example.com/api/v1", &cookies, 0),
        "sid=x"
    );
    assert_eq!(cookies_for("http://example.com/apix", &cookies, 0), "");
}

#[test]
fn workspace_read_write_uses_collection_json_and_request_files() {
    let root = std::env::temp_dir().join(format!("dawsha-http-{}", std::process::id()));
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

#[test]
fn transport_sends_to_local_listener_and_reads_response() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let address = listener.local_addr().expect("listener address");
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accepted request");
        let mut request = [0u8; 2048];
        let _ = stream.read(&mut request);
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}").expect("response written");
    });
    let request = serde_json::json!({"id":"r","name":"Local","kind":"http","method":"GET","url":format!("http://{address}/"),"headers":[],"params":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{"timeoutMs":2000}});
    let result = dawsha_http::send_http(&request, 1024, None).expect("HTTP response");
    assert_eq!(result["status"], 200);
    assert_eq!(result["bodyText"], "{\"ok\":true}");
    worker.join().expect("listener thread");
}
