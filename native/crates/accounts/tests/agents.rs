use dawsha_accounts::{
    agy_account, claude_account, claude_config_paths, claude_plan, codex_account,
    decode_jwt_payload, plan_name, read_agent_accounts, AccountKind, AgentAccounts,
    AgentAccountsCache, NO_ACCOUNT,
};
use serde_json::{json, Value};
use std::path::PathBuf;

fn jwt(payload: &Value) -> String {
    let encoded = dawsha_accounts::cipher::encode_base64(payload.to_string().as_bytes())
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string();
    format!("h.{encoded}.s")
}

#[test]
fn decodes_a_jwt_payload_without_verifying_it() {
    let token = Value::String(jwt(&json!({"email": "a@b.c"})));
    assert_eq!(
        decode_jwt_payload(Some(&token)).expect("payload")["email"],
        "a@b.c"
    );
}

#[test]
fn a_malformed_jwt_gives_nothing() {
    assert!(decode_jwt_payload(Some(&json!("nope"))).is_none());
    assert!(decode_jwt_payload(Some(&json!("a.%%%.c"))).is_none());
    assert!(decode_jwt_payload(Some(&json!("a..c"))).is_none());
    assert!(decode_jwt_payload(Some(&json!(42))).is_none());
    assert!(decode_jwt_payload(None).is_none());
}

#[test]
fn maps_known_plan_names_and_drops_unknown_ones() {
    let name = |text: &str| plan_name(Some(&json!(text)));
    assert_eq!(name("max").as_deref(), Some("Max"));
    assert_eq!(name("claude_max_20x").as_deref(), Some("Max"));
    assert_eq!(name("default_claude_pro").as_deref(), Some("Pro"));
    assert_eq!(name("plus").as_deref(), Some("Plus"));
    assert_eq!(name("Enterprise").as_deref(), Some("Enterprise"));
    assert_eq!(name("mystery-tier"), None);
    assert_eq!(plan_name(None), None);
}

#[test]
fn reads_email_and_plan_from_claude_config() {
    let config = json!({"oauthAccount": {"emailAddress": "you@example.com", "userRateLimitTier": "default_claude_max_5x"}});
    let account = claude_account(&config);
    assert_eq!(account.email.as_deref(), Some("you@example.com"));
    assert_eq!(account.plan.as_deref(), Some("Max"));
    assert_eq!(account.kind, AccountKind::Account);
    assert_eq!(claude_account(&json!({})).kind, AccountKind::None);
    assert_eq!(claude_account(&Value::Null).kind, AccountKind::None);
}

#[test]
fn a_team_seat_wins_over_a_max_rate_limit_tier_and_enterprise_over_team() {
    let team = json!({"oauthAccount": {"emailAddress": "t@example.com", "organizationType": "claude_team", "userRateLimitTier": "default_claude_max_5x"}});
    assert_eq!(claude_account(&team).plan.as_deref(), Some("Team"));
    let enterprise = json!({"oauthAccount": {"emailAddress": "e@example.com", "organizationType": "claude_enterprise", "subscriptionType": "pro"}});
    assert_eq!(
        claude_account(&enterprise).plan.as_deref(),
        Some("Enterprise")
    );
    let pro = json!({"oauthAccount": {"emailAddress": "p@example.com", "organizationType": "claude_pro", "userRateLimitTier": "default_claude_pro"}});
    assert_eq!(claude_account(&pro).plan.as_deref(), Some("Pro"));
}

#[test]
fn the_plan_falls_back_to_the_rate_limit_tier_and_is_none_without_fields() {
    let oauth =
        json!({"organizationType": "claude_max", "userRateLimitTier": "default_claude_pro"});
    assert_eq!(
        claude_plan(oauth.as_object().expect("object")).as_deref(),
        Some("Pro")
    );
    let bare = json!({"displayName": "Someone"});
    assert_eq!(claude_plan(bare.as_object().expect("object")), None);
}

#[test]
fn reads_codex_email_and_plan_from_the_id_token() {
    let auth = json!({"tokens": {"id_token": jwt(&json!({"email": "you@example.com", "https://api.openai.com/auth": {"chatgpt_plan_type": "plus"}}))}});
    let account = codex_account(&auth);
    assert_eq!(account.email.as_deref(), Some("you@example.com"));
    assert_eq!(account.plan.as_deref(), Some("Plus"));
    let no_plan = json!({"tokens": {"id_token": jwt(&json!({"email": "x@y.z"}))}});
    assert_eq!(codex_account(&no_plan).plan, None);
}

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
fn reads_antigravity_active_account() {
    assert_eq!(
        agy_account(&json!({"active": " g@x.com "}))
            .email
            .as_deref(),
        Some("g@x.com")
    );
    assert_eq!(agy_account(&json!({"active": ""})), NO_ACCOUNT);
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
    let base = std::env::temp_dir().join(format!("dawsha-agents-{}", std::process::id()));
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

#[test]
fn the_account_cache_reuses_a_reading_for_a_minute_unless_fresh_is_asked() {
    let mut cache = AgentAccountsCache::default();
    let mut reads = 0;
    let read = |counter: &mut i32| {
        *counter += 1;
        AgentAccounts {
            claude: NO_ACCOUNT,
            codex: NO_ACCOUNT,
            agy: NO_ACCOUNT,
        }
    };
    cache.get(false, 0, || read(&mut reads));
    cache.get(false, 59_000, || read(&mut reads));
    assert_eq!(reads, 1);
    cache.get(false, 61_000, || read(&mut reads));
    assert_eq!(reads, 2);
    cache.get(true, 61_001, || read(&mut reads));
    assert_eq!(reads, 3);
}
