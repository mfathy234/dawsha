use dawsha_accounts::{
    claude_config_paths, codex_account, read_agent_accounts, AccountKind, NO_ACCOUNT,
};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn codex_api_key_mode_is_reported_without_any_key() {
    let by_mode = codex_account(&json!({"auth_mode": "apikey", "OPENAI_API_KEY": "sk-secret"}));
    assert_eq!(
        by_mode,
        dawsha_accounts::AgentAccount {
            email: None,
            plan: None,
            kind: AccountKind::ApiKey
        }
    );
    assert_eq!(
        codex_account(&json!({"OPENAI_API_KEY": "sk-secret"})).kind,
        AccountKind::ApiKey
    );
    assert_eq!(
        codex_account(&json!({"tokens": {"id_token": "garbage"}})).kind,
        AccountKind::None
    );
    assert_eq!(codex_account(&json!({})), NO_ACCOUNT);
}

#[test]
fn claude_config_paths_follow_the_overrides_in_order() {
    let home = PathBuf::from(r"C:\Users\fake");
    let default = claude_config_paths(&home, None, None);
    assert_eq!(
        default,
        vec![
            home.join(".claude.json"),
            home.join(".claude").join(".claude.json")
        ]
    );
    let config_dir = PathBuf::from(r"D:\cfg");
    let with_config = claude_config_paths(&home, None, Some(&config_dir));
    assert_eq!(with_config[0], config_dir.join(".claude.json"));
    let dawsha = PathBuf::from(r"D:\portable\claude");
    let overridden = claude_config_paths(&home, Some(&dawsha), Some(&config_dir));
    assert!(!overridden.contains(&config_dir.join(".claude.json")));
    assert_eq!(overridden.last(), Some(&dawsha.join(".claude.json")));
}

#[test]
fn reads_all_three_agents_from_files_and_treats_missing_files_as_no_account() {
    let base = std::env::temp_dir().join(format!("dawsha-agents-{}", crate::support::unique()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("temp folder");
    let claude = base.join(".claude.json");
    std::fs::write(
        &claude,
        json!({"oauthAccount": {"emailAddress": "me@x.com"}}).to_string(),
    )
    .expect("write");
    let codex = base.join("auth.json");
    let agy = base.join("missing.json");
    let accounts = read_agent_accounts(
        &[base.join("absent.json"), claude],
        Some(&codex),
        Some(&agy),
    );
    assert_eq!(accounts.claude.email.as_deref(), Some("me@x.com"));
    assert_eq!(accounts.codex, NO_ACCOUNT);
    assert_eq!(accounts.agy, NO_ACCOUNT);
    let _ = std::fs::remove_dir_all(&base);
}
