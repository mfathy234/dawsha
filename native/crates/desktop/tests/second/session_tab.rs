use dawsha_desktop::session_outputs::{session_outputs, OutputKind};
use dawsha_timeline::edit_change::EditChange;
use dawsha_timeline::timeline::{TimelineEvent, TimelineKind};

fn edit(at: i64, path: &str, whole: bool, deleted: bool) -> TimelineEvent {
    let mut event = TimelineEvent::new(at, TimelineKind::Edit, path);
    event.path = Some(path.into());
    event.change = Some(EditChange {
        pieces: Vec::new(),
        whole,
        deleted,
        ..EditChange::default()
    });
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
fn a_file_outside_the_project_keeps_its_full_path_and_is_not_openable_there() {
    let events = [edit(10, "D:/elsewhere/notes/plan.md", true, false)];
    let outputs = session_outputs(&events, BASE);
    assert_eq!(outputs[0].path, "D:/elsewhere/notes/plan.md");
    assert_eq!(outputs[0].folder, "D:/elsewhere/notes");
    assert!(!outputs[0].in_project);
}
