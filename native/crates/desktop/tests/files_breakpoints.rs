use dawsha_debug::model::SourceBreakpoint;
use dawsha_desktop::app::files::assist_lsp::{changes, TextChange};
use dawsha_desktop::app::files::breakpoints::follow_edit;
use dawsha_editor::Buffer;

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn at(line: usize, condition: &str) -> SourceBreakpoint {
    SourceBreakpoint {
        line,
        enabled: true,
        condition: Some(condition.to_string()),
        hit_condition: None,
        log_message: None,
    }
}

#[test]
fn breakpoints_keep_their_line_and_detail_through_edits_above() {
    let moved = follow_edit(&lines("a\nb\nc"), &lines("new\na\nb\nc"), &[at(2, "x > 1")]);
    assert_eq!(moved, vec![at(3, "x > 1")]);
    let gone = follow_edit(&lines("a\nb\nc"), &lines("a\nc"), &[at(2, "x")]);
    assert!(gone.is_empty());
}

#[test]
fn server_edits_that_overlap_change_nothing() {
    let buffer = Buffer::new("abcdef");
    let edit = |from, to| TextChange {
        range: ((0, from), (0, to)),
        text: "z".to_string(),
    };
    assert!(changes(&buffer, &[edit(0, 3), edit(2, 4)]).is_none());
    assert_eq!(
        changes(&buffer, &[edit(3, 4), edit(0, 1)]).map(|list| list.len()),
        Some(2)
    );
}
