use dawsha_desktop::app::files::assist_lsp::{changes, TextChange};
use dawsha_editor::Buffer;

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
