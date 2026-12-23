//! A press on a change acts on the hunk that holds it and no other, and a shortcut types nothing over the text.

use dawsha_desktop::app::files::editor::typed_text;
use dawsha_desktop::app::files::editor_actions::hunk_at;
use dawsha_desktop::app::files::editor_marks::GitMarks;
use dawsha_desktop::files_ui::ScmHunk;
use iced::keyboard::Modifiers;

fn hunk(start: usize, count: usize) -> ScmHunk {
    ScmHunk {
        coordinates: [start, count, start, count],
        patch: String::new(),
    }
}

#[test]
fn a_change_press_takes_only_its_own_hunk() {
    let git = GitMarks::new(String::new(), vec![hunk(3, 4), hunk(20, 2)]);
    assert_eq!(hunk_at(&git, 2), Some(&git.hunks[0]));
    assert_eq!(hunk_at(&git, 5), Some(&git.hunks[0]));
    assert_eq!(hunk_at(&git, 6), None);
    assert_eq!(hunk_at(&git, 19), Some(&git.hunks[1]));
}

#[test]
fn only_typed_text_replaces_the_selection() {
    assert_eq!(typed_text(Some("A"), Modifiers::SHIFT), Some("A"));
    assert_eq!(
        typed_text(Some("{"), Modifiers::CTRL | Modifiers::ALT),
        Some("{")
    );
    assert_eq!(typed_text(Some("a"), Modifiers::CTRL), None);
    assert_eq!(typed_text(Some("\r"), Modifiers::empty()), None);
}
