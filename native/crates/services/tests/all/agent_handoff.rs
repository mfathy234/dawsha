//! What leaves for an agent never carries a secret.

use dawsha_services::agent_handoff::{debug_prompt, Target};
use dawsha_services::service_logs::LogRow;

#[test]
fn secrets_in_log_lines_are_masked_before_they_reach_a_prompt() {
    let secrets = [
        "Authorization: Bearer abc.def.ghi",
        "password=hunter2secret",
        "connecting to https://admin:s3cretpw@host/db",
        "key sk-abcdefghijklmnop1234",
        "error id 0123456789abcdef0123456789abcdef",
    ];
    let rows: Vec<LogRow> = secrets
        .iter()
        .map(|line| LogRow {
            name: "api".into(),
            message: (*line).into(),
            level: "error".into(),
        })
        .collect();
    let prompt = debug_prompt(&Target::default(), &rows, None);
    for secret in [
        "abc.def.ghi",
        "hunter2secret",
        "s3cretpw",
        "sk-abcdefghijklmnop1234",
        "0123456789abcdef0123456789abcdef",
    ] {
        assert!(!prompt.contains(secret), "{secret} leaked");
    }
}
