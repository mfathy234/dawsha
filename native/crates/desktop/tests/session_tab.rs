use dawsha_desktop::session_outputs::{session_outputs, OutputKind};
use dawsha_desktop::session_service::load_outputs;
use dawsha_timeline::edit_change::EditChange;
use dawsha_timeline::log_tail::LogAgent;
use dawsha_timeline::log_tail::LogRequest;
use dawsha_timeline::timeline::{EditStatus, TimelineEvent, TimelineKind};

fn edit(at: i64, path: &str, whole: bool, deleted: bool) -> TimelineEvent {
    let mut event = TimelineEvent::new(at, TimelineKind::Edit, path);
    event.path = Some(path.into());
    event.change = Some(EditChange {
        pieces: Vec::new(),
        whole,
        deleted,
    });
    event
}

fn read(at: i64, path: &str) -> TimelineEvent {
    let mut event = TimelineEvent::new(at, TimelineKind::Read, path);
    event.paths = Some(vec![path.into()]);
    event
}

const BASE: &str = "C:/work/app";

#[test]
fn a_whole_new_file_is_new_and_lists_its_folder_and_name() {
    let events = [edit(10, "C:/work/app/src/new.rs", true, false)];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].path, "src/new.rs");
    assert_eq!(outputs[0].name, "new.rs");
    assert_eq!(outputs[0].folder, "src");
    assert_eq!(outputs[0].kind, OutputKind::New);
    assert_eq!(outputs[0].kind.label(), "new");
    assert!(outputs[0].in_project);
}

#[test]
fn a_file_read_before_the_write_counts_as_edited() {
    let events = [
        read(5, "C:/work/app/a.txt"),
        edit(10, "C:/work/app/a.txt", true, false),
    ];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs[0].kind, OutputKind::Edited);
    assert_eq!(outputs[0].folder, "");
}

#[test]
fn a_later_edit_keeps_the_kind_of_the_first_and_the_newest_time() {
    let events = [
        edit(10, "C:/work/app/b.rs", true, false),
        edit(20, "C:/work/app/b.rs", false, false),
    ];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].kind, OutputKind::New);
    assert_eq!(outputs[0].at, 20);
}

#[test]
fn a_deleted_file_and_a_failed_edit_are_left_out() {
    let mut failed = edit(30, "C:/work/app/c.rs", true, false);
    failed.edit_status = Some(EditStatus::Failed);
    let events = [
        edit(10, "C:/work/app/gone.rs", true, false),
        edit(20, "C:/work/app/gone.rs", false, true),
        failed,
    ];
    assert!(session_outputs(&events, BASE).is_empty());
}

#[test]
fn files_come_newest_first_and_paths_compare_without_case() {
    let events = [
        edit(10, "C:/work/app/Readme.md", true, false),
        edit(40, "C:/work/app/src/main.rs", true, false),
        edit(30, "C:/work/app/readme.md", false, false),
    ];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[0].name, "main.rs");
    assert_eq!(
        outputs[1].name, "readme.md",
        "the newest event's spelling wins, as in Electron"
    );
    assert_eq!(outputs[1].at, 30);
}

#[test]
fn a_file_outside_the_project_keeps_its_full_path_and_is_not_openable_there() {
    let events = [edit(10, "D:/elsewhere/notes/plan.md", true, false)];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs[0].path, "D:/elsewhere/notes/plan.md");
    assert_eq!(outputs[0].folder, "D:/elsewhere/notes");
    assert!(!outputs[0].in_project);
}

#[test]
fn arabic_file_names_are_listed_as_written() {
    let events = [edit(10, "C:/work/app/تقرير/ملف.md", true, false)];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs[0].name, "ملف.md");
    assert_eq!(outputs[0].folder, "تقرير");
}

#[test]
fn windows_backslash_paths_are_recognised_as_outside_the_project_when_absolute() {
    let events = [edit(10, "\\\\server\\share\\a.txt", true, false)];
    let outputs = session_outputs(&events, BASE);
    assert!(!outputs[0].in_project);
}

#[test]
fn no_events_means_no_outputs() {
    assert!(session_outputs(&[], BASE).is_empty());
}

#[test]
fn without_a_session_there_is_no_log_and_nothing_to_list() {
    assert_eq!(load_outputs(None, None), Ok(Vec::new()));
}

#[test]
fn a_log_request_without_the_agents_folders_is_an_error() {
    let request = LogRequest {
        agent: LogAgent::Claude,
        session_id: Some("abc".into()),
        folder: BASE.into(),
        version: None,
    };
    assert!(load_outputs(None, Some(request)).is_err());
}

#[test]
fn a_session_id_with_no_log_file_lists_nothing() {
    let root = std::env::temp_dir().join(format!(
        "dawsha-desktop-{}-session-none",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("projects")).expect("temp folder");
    let homes = dawsha_sessions::SessionHomes {
        claude_projects: root.join("projects"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let request = LogRequest {
        agent: LogAgent::Claude,
        session_id: Some("missing-session".into()),
        folder: BASE.into(),
        version: None,
    };
    assert_eq!(load_outputs(Some(&homes), Some(request)), Ok(Vec::new()));
    let _ = std::fs::remove_dir_all(&root);
}
