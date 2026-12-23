use dawsha_mcp::{
    add_server, folder_trusted, list_servers, read_snapshot, save_atomically, ServerDraft,
};
use std::fs;
use std::path::PathBuf;

fn temp_dir(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-mcp-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("test temp directory should be created");
    path
}

#[test]
fn reads_and_adds_servers_without_losing_unknown_json_or_toml() {
    let dir = temp_dir("formats");
    let claude = dir.join("claude.json");
    let codex = dir.join("config.toml");
    fs::write(&claude, "{\n  \"custom\": 7,\n  \"mcpServers\": {}\n}\n").expect("fixture write");
    fs::write(&codex, "model = \"gpt\" # keep\n").expect("fixture write");
    let draft = ServerDraft::stdio("tools", "npx", vec!["-y".into()]);
    add_server(&claude, "claude", "user", None, &draft).expect("Claude server add");
    add_server(&codex, "codex", "user", None, &draft).expect("Codex server add");
    assert_eq!(list_servers(&claude, &[], &codex).expect("list").len(), 2);
    let json = fs::read_to_string(claude).expect("read fixture");
    assert!(json.contains("\"custom\": 7"));
    let toml = fs::read_to_string(codex).expect("read fixture");
    assert!(toml.contains("model = \"gpt\" # keep"));
    assert!(toml.contains("[mcp_servers.tools]"));
}

#[test]
fn safe_write_keeps_old_file_when_snapshot_is_stale() {
    let dir = temp_dir("stale");
    let path = dir.join("config.json");
    fs::write(&path, "old").expect("fixture write");
    let snapshot = read_snapshot(&path).expect("snapshot");
    fs::write(&path, "changed").expect("update fixture");
    assert!(save_atomically(&path, "new", &snapshot).is_err());
    assert_eq!(fs::read_to_string(path).expect("read fixture"), "changed");
}

#[test]
fn keeps_arabic_json_values_and_matches_windows_project_trust_paths() {
    let dir = temp_dir("arabic");
    let folder = r"C:\Code\مشروع";
    let path = dir.join("claude.json");
    fs::write(
        &path,
        r#"{"label":"مرحبا","projects":{"C:/Code/مشروع":{"hasTrustDialogAccepted":true}},"mcpServers":{"خادم":{"command":"node"}}}"#,
    )
    .expect("write fixture");
    let text = fs::read_to_string(&path).expect("read fixture");
    assert!(folder_trusted(Some(&text), PathBuf::from(folder).as_path()));
    let servers = list_servers(&path, &[], &dir.join("missing.toml")).expect("list fixture");
    assert_eq!(servers[0].name, "خادم");
}

#[test]
fn server_draft_debug_hides_secret_values() {
    let mut draft = dawsha_mcp::ServerDraft::stdio("demo", "node", vec![]);
    draft.env.push(("TOKEN".into(), "private-value".into()));
    let shown = format!("{draft:?}");
    assert!(shown.contains("TOKEN=••••"));
    assert!(!shown.contains("private-value"));
}
