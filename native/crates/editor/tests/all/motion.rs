use dawsha_editor::motion::{word_left, word_right};
use dawsha_editor::Buffer;

#[test]
fn word_moves_stop_at_separators_and_word_ends() {
    let buffer = Buffer::new("foo.bar baz");
    assert_eq!(word_right(&buffer, 0), 3);
    assert_eq!(word_right(&buffer, 3), 7);
    assert_eq!(word_right(&buffer, 7), 11);
    assert_eq!(word_left(&buffer, 11), 8);
    assert_eq!(word_left(&buffer, 8), 4);
}
