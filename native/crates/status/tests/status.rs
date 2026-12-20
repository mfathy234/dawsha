use dawsha_status::{
    bridge_status, initial_attention, install_bridge, parse_status_payload, read_status_dir,
    step_attention, tab_status, waiting_session_ids, Attention, AttentionObservation,
    BridgeLocations, ModelFamily, ObservedStatus, SessionState,
};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn root() -> PathBuf {
    let p = std::env::temp_dir().join(format!("dawsha-status-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).expect("temp dir");
    p
}

#[test]
fn parses_payload_and_arabic_cwd() {
    let info = parse_status_payload(r#"{"session_id":"s","cwd":"C:\\مشروع","model":{"id":"claude-opus","display_name":"Opus (fast)"},"context_window":{"used_percentage":140},"rate_limits":{"seven_day":{"used_percentage":25,"resets_at":42}}}"#, 9).expect("payload");
    assert_eq!(info.family, ModelFamily::Opus);
    assert_eq!(info.model_name.as_deref(), Some("Opus"));
    assert_eq!(info.cwd.as_deref(), Some("C:\\مشروع"));
    assert_eq!(info.context_percent, Some(100.0));
    assert_eq!(info.rate_limits[0].resets_at, Some(42_000.0));
    assert!(parse_status_payload("[]", 1).is_none());
    assert!(parse_status_payload("", 1).is_none());
}

#[test]
fn reads_status_files_and_skips_missing_directory() {
    let dir = root();
    fs::write(dir.join("s.json"), r#"{"session_id":"عربي"}"#).expect("write");
    fs::write(dir.join("bad.json"), "no").expect("write");
    let mut cache = HashMap::new();
    let found = read_status_dir(&dir, &mut cache, SystemTime::now());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].session_id, "عربي");
    assert!(read_status_dir(&dir.join("missing"), &mut cache, SystemTime::now()).is_empty());
}

#[test]
fn bridge_installs_and_reads_windows_path_without_touching_home() {
    let dir = root();
    let settings = dir.join("claude-home").join("settings.json");
    fs::create_dir_all(settings.parent().expect("parent")).expect("mkdir");
    fs::write(&settings, "{\n\t\"theme\": \"dark\"\n}").expect("settings");
    let where_ = BridgeLocations {
        settings_path: settings.clone(),
        bin_dir: dir.join("bin"),
        status_dir: dir.join("status"),
        node_path: Some(PathBuf::from("node.exe")),
    };
    assert!(matches!(
        install_bridge(&where_),
        dawsha_status::BridgeResult::Ok { .. }
    ));
    assert!(bridge_status(&where_).installed);
    let saved = fs::read_to_string(&settings).expect("read");
    assert!(saved.contains("statusLine"));
    assert!(dir.join("claude-home/settings.json.dawsha-backup").exists());
}

#[test]
fn attention_and_tab_mapping_match_shared_rules() {
    let mut memory = initial_attention();
    let step = step_attention(
        memory,
        AttentionObservation {
            status: ObservedStatus::Idle,
            waiting: true,
            focused: false,
            visible: false,
            window_focused: false,
            now: Some(10),
        },
    );
    assert_eq!(step.memory.attention, Attention::Needs);
    assert_eq!(step.notify, Some(Attention::Needs));
    memory = step.memory;
    assert_eq!(
        step_attention(
            memory,
            AttentionObservation {
                status: ObservedStatus::Idle,
                waiting: false,
                focused: false,
                visible: true,
                window_focused: true,
                now: Some(500)
            }
        )
        .memory
        .attention,
        Attention::Needs
    );
    assert_eq!(
        tab_status(SessionState::Idle, 0, 12 * 60_000, false).text,
        "12m"
    );
    assert_eq!(
        tab_status(SessionState::Needs, 0, 0, true).text,
        "Needs you"
    );
    let sessions = vec![
        ("a".into(), false, false, "needs".into()),
        ("b".into(), true, true, "needs".into()),
    ];
    assert_eq!(waiting_session_ids(&sessions), vec!["a"]);
    let _ = Duration::ZERO;
}
