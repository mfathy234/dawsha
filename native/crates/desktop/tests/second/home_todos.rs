//! The to-dos and daily notes are the person's own words: a save and a read must keep them.

use dawsha_desktop::home_todos::{added, noted, toggled};
use dawsha_desktop::settings::{parse, to_json, Settings};

#[test]
fn todos_and_notes_survive_a_save_and_a_read() {
    let todos = added(&[], "مراجعة README", Some("C:\\work\\app".into()), 1);
    let todos = added(&todos, "Ship it", None, 2);
    let first = todos[0].id.clone();
    let settings = Settings {
        home_todos: toggled(&todos, &first),
        home_notes: noted(
            &Default::default(),
            "2026-12-23",
            "Blocked on review\nPick up tomorrow",
        ),
        ..Settings::default()
    };
    let (read, _) = parse(&to_json(&settings));
    assert_eq!(read.home_todos, settings.home_todos);
    assert_eq!(read.home_notes, settings.home_notes);
}
