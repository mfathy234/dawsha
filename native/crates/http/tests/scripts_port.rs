use dawsha_http::{run_script, script_request, ScriptInput};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn input() -> ScriptInput {
    ScriptInput {
        request: json!({"id":"r","name":"Arabic request","url":"http://127.0.0.1","headers":[],"body":{"type":"none"},"scripts":{"preRequest":"","postResponse":""}}),
        response: Some(
            json!({"status":200,"statusText":"OK","bodyText":"{\"value\":3}","headers":[],"timing":{"totalMs":12},"bodyBytes":11}),
        ),
        phase: "post".to_owned(),
        variables: BTreeMap::new(),
        iteration_data: BTreeMap::from([(
            "row".to_owned(),
            "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}".to_owned(),
        )]),
        environment: BTreeMap::new(),
        collection: BTreeMap::new(),
        globals: BTreeMap::new(),
    }
}

fn response() -> Value {
    json!({"status":200,"statusText":"OK","bodyText":"{\"x\":1}","headers":[],"timing":{"totalMs":2},"bodyBytes":7})
}

#[test]
fn electron_runtime_file_matches_source_template() {
    let source = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../src/main/http/scriptsRuntime.ts"),
    )
    .expect("Electron runtime source should exist");
    let expected = source
        .split_once("String.raw`")
        .and_then(|(_, rest)| rest.rsplit_once('`').map(|(runtime, _)| runtime))
        .expect("runtime template should exist");
    assert_eq!(include_str!("../src/scripts_runtime.js"), expected);
}

#[test]
fn runs_electron_expect_chains_and_preserves_arabic_iteration_data() {
    let output = run_script(
        "pm.test('chains',()=>{ pm.expect(pm.response).to.have.property('code',200); pm.expect(3).to.be.within(2,4); pm.expect('abc').to.match(/^a/); pm.expect(2).to.be.oneOf([1,2]); pm.expect([1,2]).to.have.deep.members([2,1]); pm.expect(2).to.not.equal(3); pm.expect(2).to.be.at.least(2).and.at.most(2); }); pm.test('iteration',()=>pm.expect(pm.iterationData.get('row')).to.equal('\\u{0645}\\u{0631}\\u{062D}\\u{0628}\\u{0627}'));",
        input(),
        &mut |_: Value| Err("unexpected request".to_owned()),
    )
    .expect("script should run");
    assert_eq!(
        output.tests,
        vec![
            json!({"name":"chains","passed":true}),
            json!({"name":"iteration","passed":true})
        ]
    );
}

#[test]
fn send_request_supports_callback_and_await() {
    let output = run_script(
        "pm.sendRequest('http://localhost/callback',(error,res)=>{pm.test('callback',()=>pm.expect(res.json().x).to.equal(1));}); pm.test('await',async()=>{const res=await pm.sendRequest({url:'http://localhost/await',method:'GET'}); pm.expect(res.code).to.equal(200);});",
        input(),
        &mut |request: Value| {
            assert!(request["url"]
                .as_str()
                .is_some_and(|url| url.starts_with("http://localhost/")));
            Ok(response())
        },
    )
    .expect("requests should run");
    assert_eq!(output.tests.len(), 2);
    assert!(output.tests.iter().all(|test| test["passed"] == true));
}

#[test]
fn rejects_more_than_one_hundred_script_requests() {
    let script = "for(let i=0;i<101;i++) pm.sendRequest('http://localhost');";
    let error = run_script(script, input(), &mut |_: Value| Ok(response()))
        .expect_err("request cap should reject");
    assert_eq!(error, "Script request limit exceeded");
}

#[test]
fn captures_callback_exceptions_without_crashing_runtime() {
    let output = run_script(
        "pm.sendRequest('http://localhost',()=>{throw new Error('callback broke')});",
        input(),
        &mut |_: Value| Ok(response()),
    )
    .expect("callback exceptions are logged");
    assert!(output
        .logs
        .iter()
        .any(|log| log["text"] == "callback broke"));
}

#[test]
fn reports_script_timeout() {
    let error = run_script("while(true) {}", input(), &mut |_: Value| {
        Err("unexpected".to_owned())
    })
    .expect_err("script should time out");
    assert_eq!(error, "Script timed out after 5 seconds");
}

#[test]
fn masks_secrets_and_rejects_new_file_paths() {
    let mut value = input();
    value
        .environment
        .insert("token".to_owned(), "private-token".to_owned());
    let error = run_script(
        "pm.request.body={type:'binary',file:'C:/private.txt'}",
        value.clone(),
        &mut |_: Value| Err("unexpected".to_owned()),
    )
    .expect_err("new file paths should be rejected");
    assert!(error.contains("cannot introduce filesystem file paths"));
    value.request["body"] = json!({"type":"binary","file":"C:/safe.txt"});
    let output = run_script(
        "console.log(pm.environment.get('token'))",
        value,
        &mut |_: Value| Err("unexpected".to_owned()),
    )
    .expect("script should run");
    assert_eq!(output.logs[0]["text"], "\u{2022}\u{2022}\u{2022}\u{2022}");
}

#[test]
fn shapes_compact_request_objects_and_rejects_file_bodies() {
    let original = input().request;
    let request = script_request(
        json!({"url":{"raw":"http://localhost/check"},"method":"post","header":{"X-Test":"\\u{0645}\\u{0631}\\u{062D}\\u{0628}\\u{0627}"},"body":{"mode":"raw","raw":"payload"}}),
        &original,
    )
    .expect("compact request should be converted");
    assert_eq!(request["url"], "http://localhost/check");
    assert_eq!(request["method"], "POST");
    assert_eq!(request["headers"][0]["key"], "X-Test");
    assert_eq!(request["headers"][0]["enabled"], true);
    assert_eq!(
        request["body"],
        json!({"type":"raw","language":"text","text":"payload"})
    );
    let error = script_request(
        json!({"url":"http://localhost","body":{"mode":"file"}}),
        &original,
    )
    .expect_err("script request must not introduce file access");
    assert_eq!(error, "Script requests cannot access filesystem files");
}
