use dawsha_store::shell_history::ShellHistory;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn keeps_at_most_500_newest_commands_per_project_across_app_sessions() {
    let folder = temp("history-cap");
    let mut history = ShellHistory::open(&folder).expect("history should open");
    for i in 0..502_i64 {
        history
            .add("project", &format!("echo {i}"), "/worktree", i)
            .expect("add");
    }
    history
        .add("other", "git status", "/other", 1)
        .expect("add");
    let restored = ShellHistory::open(&folder).expect("history should reopen");
    assert_eq!(restored.list("project").len(), 500);
    let newest = &restored.list("project")[0];
    assert_eq!(newest.command, "echo 501");
    assert_eq!(newest.cwd, "/worktree");
    assert_eq!(restored.list("other").len(), 1);
    history.add("project", "\x1b[2J", "/", 999).expect("add");
    assert_eq!(history.list("project").len(), 500);
}

#[test]
fn a_missing_file_gives_an_empty_history_and_add_creates_the_folder() {
    let folder = temp("history-missing").join("nested");
    let mut history = ShellHistory::open(&folder).expect("history should open");
    assert!(history.list("project").is_empty());
    history
        .add("project", "cargo test", "C:\\work\\api", 5)
        .expect("add");
    assert!(folder.join("shell-history.json").is_file());
    assert_eq!(
        ShellHistory::open(&folder)
            .expect("history should reopen")
            .list("project")[0]
            .cwd,
        "C:\\work\\api"
    );
}

#[test]
fn a_damaged_file_is_moved_aside_before_a_new_history_is_saved() {
    let folder = temp("history-damaged");
    std::fs::create_dir_all(&folder).expect("dir");
    std::fs::write(folder.join("shell-history.json"), "{broken").expect("write");
    let mut history = ShellHistory::open(&folder).expect("damaged history should recover");
    assert!(history.recovered());
    assert!(history.list("project").is_empty());
    history
        .add("project", "ls", "/", 1)
        .expect("new history should save");
    let backup = std::fs::read_dir(&folder)
        .expect("history folder should be readable")
        .filter_map(Result::ok)
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("shell-history.damaged-")
        })
        .expect("damaged history should be preserved");
    assert_eq!(
        std::fs::read(backup.path()).expect("read damaged backup"),
        b"{broken"
    );
    assert_eq!(
        ShellHistory::open(&folder)
            .expect("new history should open")
            .list("project")[0]
            .command,
        "ls"
    );
}

#[test]
fn drops_invalid_entries_when_loading() {
    let folder = temp("history-invalid");
    std::fs::create_dir_all(&folder).expect("dir");
    let text = r#"{"project":[
        {"command":"good","cwd":"/a","at":1},
        {"command":"bell\u0007","cwd":"/a","at":2},
        {"command":"no cwd","at":3},
        {"command":"   ","cwd":"/a","at":4},
        {"command":"no time","cwd":"/a"},
        "not an object"
    ],"broken":"not a list"}"#;
    std::fs::write(folder.join("shell-history.json"), text).expect("write");
    let history = ShellHistory::open(&folder).expect("history should open");
    let commands: Vec<String> = history
        .list("project")
        .into_iter()
        .map(|e| e.command)
        .collect();
    assert_eq!(commands, vec!["good".to_string()]);
    assert!(history.list("broken").is_empty());
}

#[test]
fn refuses_blank_control_character_and_oversize_commands() {
    let folder = temp("history-refuse");
    let mut history = ShellHistory::open(&folder).expect("history should open");
    history.add("project", "   ", "/", 1).expect("add");
    history.add("project", "bad\x7f", "/", 2).expect("add");
    history
        .add("project", &"a".repeat(8001), "/", 3)
        .expect("add");
    assert!(history.list("project").is_empty());
    history
        .add("project", &"a".repeat(8000), "/", 4)
        .expect("add");
    assert_eq!(history.list("project").len(), 1);
}

#[test]
fn keeps_multiline_tabs_and_arabic_commands() {
    let folder = temp("history-text");
    let mut history = ShellHistory::open(&folder).expect("history should open");
    history
        .add("project", "echo one\n\techo two", "/", 1)
        .expect("add");
    history
        .add("project", "cd مشروع\\العربي", "C:\\مشروع", 2)
        .expect("add");
    let restored = ShellHistory::open(&folder)
        .expect("history should reopen")
        .list("project");
    assert_eq!(restored[0].command, "cd مشروع\\العربي");
    assert_eq!(restored[0].cwd, "C:\\مشروع");
    assert_eq!(restored[1].command, "echo one\n\techo two");
}

#[test]
fn leaves_no_temporary_file_behind() {
    let folder = temp("history-atomic");
    let mut history = ShellHistory::open(&folder).expect("history should open");
    history.add("project", "pwd", "/", 1).expect("add");
    assert!(!folder.join("shell-history.json.tmp").exists());
}

#[test]
fn simultaneous_saves_keep_both_commands() {
    let folder = temp("history-concurrent");
    let mut first = ShellHistory::open(&folder).expect("first history should open");
    let mut second = ShellHistory::open(&folder).expect("second history should open");
    let left = std::thread::spawn(move || first.add("project", "left", "/", 1));
    let right = std::thread::spawn(move || second.add("project", "right", "/", 2));
    left.join().expect("first save thread").expect("first save");
    right
        .join()
        .expect("second save thread")
        .expect("second save");
    let commands: Vec<String> = ShellHistory::open(&folder)
        .expect("history should reopen")
        .list("project")
        .into_iter()
        .map(|entry| entry.command)
        .collect();
    assert_eq!(commands.len(), 2);
    assert!(commands.iter().any(|command| command == "left"));
    assert!(commands.iter().any(|command| command == "right"));
}
