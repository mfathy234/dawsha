use dawsha_sessions::watch::{changed_projects, folder_stamps};
use dawsha_sessions::{Project, SessionHomes};
use std::path::PathBuf;

fn temp() -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-session-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("create isolated test folder");
    path
}

#[test]
fn a_new_real_session_file_changes_only_its_project_stamp() {
    let root = temp();
    let homes = SessionHomes {
        claude_projects: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let first = Project {
        id: "first".into(),
        name: "First".into(),
        folder: r"C:\work\first".into(),
    };
    let second = Project {
        id: "second".into(),
        name: "Second".into(),
        folder: r"C:\work\second".into(),
    };
    let before = folder_stamps(&[first.clone(), second.clone()], &homes);
    let slug = dawsha_agents::claude::project_slug(&first.folder);
    let session_dir = homes.claude_projects.join(slug);
    std::fs::create_dir_all(&session_dir).expect("create Claude session folder");
    std::fs::write(
        session_dir.join("00000000-0000-4000-8000-000000000001.jsonl"),
        "{}\n",
    )
    .expect("write a session file");
    let after = folder_stamps(&[first, second], &homes);

    assert_eq!(changed_projects(&before, &after), vec!["first"]);
}
