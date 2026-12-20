use dawsha_chat::todo;
use std::fs;

#[test]
fn reads_nested_todo_progress_and_arabic_step() {
    let path = std::env::temp_dir().join(format!("dawsha-todo-{}.json", std::process::id()));
    fs::write(&path, r#"{"plan":{"steps":[{"text":"تم","status":"completed"},{"text":"Build","status":"in_progress","active":"Building"}]}}"#).unwrap();
    let progress = todo::read(&path).unwrap();
    assert_eq!((progress.done, progress.total), (1, 2));
    assert_eq!(progress.current, "Building");
    let _ = fs::remove_file(path);
}
