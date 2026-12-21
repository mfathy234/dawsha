//! Ported HTTP request-building behavior from the Electron HTTP unit tests.

use dawsha_http::{
    apply_auth, cookies_for, describe_variables, merge_cookies, resolve_auth,
    validate_http_request, Cookie,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[test]
fn validates_complete_http_request_shape_and_bounds_text() {
    let valid = request("https://example.test/مرحبا");
    assert!(validate_http_request(&valid).is_ok());
    let mut missing = valid.clone();
    missing["body"] = Value::Null;
    assert!(validate_http_request(&missing).is_err());
    let mut nul = valid.clone();
    nul["url"] = json!("https://example.test/\u{0000}");
    assert!(validate_http_request(&nul).is_err());
}

#[test]
fn resolves_environment_before_collection_then_globals_and_hides_secrets() {
    let workspace = json!({
        "collections":[{"id":"c","variables":[{"key":"scope","value":"collection","enabled":true},{"key":"path","value":"/api","enabled":true}]}],
        "environments":[{"id":"e","variables":[{"key":"scope","type":"default","currentValue":"","sharedValue":"env","enabled":true},{"key":"apiKey","type":"secret","currentValue":"private","sharedValue":"","enabled":true}]}],
        "globals":[{"key":"scope","type":"default","currentValue":"global","sharedValue":"","enabled":true}]
    });
    let result = describe_variables(
        &workspace,
        Some("c"),
        Some("e"),
        &[
            "scope".into(),
            "path".into(),
            "apiKey".into(),
            "$guid".into(),
        ],
    );
    assert_eq!(result[0]["value"], "env");
    assert_eq!(result[1]["value"], "/api");
    assert_eq!(result[2]["value"], Value::Null);
    assert_eq!(result[3]["source"], "built-in");
    assert_eq!(
        dawsha_http::resolve_variable(&workspace, Some("c"), Some("e"), "scope").as_deref(),
        Some("env")
    );
    assert_eq!(
        dawsha_http::resolve_variable(&workspace, Some("c"), Some("e"), "apiKey").as_deref(),
        Some("private")
    );
}

#[test]
fn dynamic_variables_are_resolved_and_collection_auth_is_inherited() {
    let replaced = dawsha_http::replace_variables("{{ $guid }} {{ $timestamp }} {{missing}}", &[]);
    assert!(!replaced.contains("{{ $guid }}"));
    assert!(!replaced.contains("{{ $timestamp }}"));
    assert!(replaced.contains("{{missing}}"));
    let collection = json!({"type":"basic","username":"u","password":"p"});
    let folder = json!({"type":"inherit"});
    let request = json!({"type":"inherit"});
    assert_eq!(
        resolve_auth(&request, Some(&folder), Some(&collection)),
        &collection
    );
}

#[test]
fn applies_basic_bearer_and_api_key_authentication() {
    let mut url = "https://example.test/a".to_owned();
    let mut headers = BTreeMap::new();
    apply_auth(
        &json!({"type":"basic","username":"u","password":"p"}),
        &mut url,
        &mut headers,
    )
    .unwrap();
    assert_eq!(headers["authorization"], "Basic dTpw");
    apply_auth(
        &json!({"type":"bearer","token":"abc"}),
        &mut url,
        &mut headers,
    )
    .unwrap();
    assert_eq!(headers["authorization"], "Bearer abc");
    apply_auth(
        &json!({"type":"apikey","key":"X-Key","value":"a b","addTo":"query"}),
        &mut url,
        &mut headers,
    )
    .unwrap();
    assert!(url.ends_with("?X-Key=a+b"));
    assert!(apply_auth(&json!({"type":"ntlm"}), &mut url, &mut headers).is_err());
}

#[test]
fn signs_aws_requests_with_v4_headers() {
    let mut url = "https://s3.example.test/object?z=2&a=1".to_owned();
    let mut headers = BTreeMap::from([("x-amz-date".into(), "20240102T030405Z".into())]);
    apply_auth(&json!({"type":"aws","accessKey":"AKID","secretKey":"secret","region":"us-east-1","service":"s3"}), &mut url, &mut headers).unwrap();
    assert!(headers["authorization"]
        .starts_with("AWS4-HMAC-SHA256 Credential=AKID/20240102/us-east-1/s3/aws4_request"));
    assert_eq!(headers["x-amz-content-sha256"].len(), 64);
}

#[test]
fn cookie_domain_path_and_expiry_rules_match_browser_scope() {
    let jar = merge_cookies(
        "https://api.example.com/a/b",
        &["sid=1; Domain=example.com; Path=/a".into()],
        &[],
        1000,
    );
    assert_eq!(
        cookies_for("https://www.example.com/a/c", &jar, 1001),
        "sid=1"
    );
    assert_eq!(cookies_for("https://www.example.com/ab", &jar, 1001), "");
    assert!(merge_cookies(
        "https://api.example.com/",
        &["bad=1; Domain=com".into()],
        &[],
        1000
    )
    .is_empty());
    let expired = merge_cookies(
        "http://localhost/a",
        &["old=1; Max-Age=0".into()],
        &[],
        1000,
    );
    assert!(expired.is_empty());
    let dated = merge_cookies(
        "http://localhost/a",
        &["old=1; Expires=Thu, 01 Jan 1970 00:00:00 GMT".into()],
        &[],
        1,
    );
    assert!(dated.is_empty());
    let cookie = Cookie {
        name: "x".into(),
        value: "1".into(),
        domain: "localhost".into(),
        path: "/".into(),
        expires: None,
        http_only: false,
        secure: false,
    };
    assert_eq!(cookies_for("http://localhost/", &[cookie], 0), "x=1");
}

#[test]
fn digest_challenge_is_retried_against_a_loopback_listener() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener binds");
    let address = listener
        .local_addr()
        .expect("listener address is available");
    let server = thread::spawn(move || {
        for attempt in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                return false;
            };
            let mut buffer = [0_u8; 4096];
            let Ok(count) = stream.read(&mut buffer) else {
                return false;
            };
            let request = String::from_utf8_lossy(&buffer[..count]);
            if attempt == 0 {
                if !request.starts_with("GET /digest HTTP/") {
                    return false;
                }
                let response = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Digest realm=\"test\", nonce=\"n1\", qop=\"auth\", algorithm=SHA-256\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                if stream.write_all(response.as_bytes()).is_err() {
                    return false;
                }
            } else {
                let authorized = request
                    .to_ascii_lowercase()
                    .contains("authorization: digest ");
                let response = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                if stream.write_all(response.as_bytes()).is_err() {
                    return false;
                }
                return authorized;
            }
        }
        false
    });
    let request = json!({"kind":"http","method":"GET","url":format!("http://{address}/digest"),"headers":[],"params":[],"body":{"type":"none"},"auth":{"type":"digest","username":"user","password":"password"},"settings":{"timeoutMs":1000}});
    let result = dawsha_http::send_http(&request, 1024, None);
    assert!(result.is_ok(), "{result:?}");
    assert!(server.join().unwrap_or(false));
}

fn request(url: &str) -> Value {
    json!({"id":"r","name":"Request","kind":"http","method":"GET","url":url,"params":[],"pathVariables":[],"headers":[],"body":{"type":"none"},"auth":{"type":"none"},"scripts":{"preRequest":"","postResponse":""},"settings":{},"examples":[]})
}

#[test]
fn request_files_stay_inside_the_project() {
    let base = std::env::temp_dir().join(format!("dawsha-http-confine-{}", std::process::id()));
    let project = base.join("project");
    std::fs::create_dir_all(project.join("data")).unwrap();
    std::fs::write(project.join("data").join("body.bin"), b"ok").unwrap();
    std::fs::write(base.join("outside.txt"), b"secret").unwrap();
    let root = project.to_str().unwrap();

    assert!(dawsha_http::resolve_file("data/body.bin", Some(root)).is_ok());
    assert!(dawsha_http::resolve_file("../outside.txt", Some(root)).is_err());
    let absolute = base.join("outside.txt");
    assert!(dawsha_http::resolve_file(absolute.to_str().unwrap(), Some(root)).is_err());
    assert!(dawsha_http::resolve_file("missing.bin", Some(root)).is_err());
    assert!(dawsha_http::resolve_file("data/body.bin", None).is_err());
    assert!(dawsha_http::resolve_file(".", Some(root)).is_err());

    std::fs::remove_dir_all(&base).unwrap();
}
