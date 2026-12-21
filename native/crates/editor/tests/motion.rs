use dawsha_editor::motion::{
    grapheme_left, grapheme_right, home, vertical, word_at, word_left, word_right,
};
use dawsha_editor::Buffer;

#[test]
fn a_combining_mark_moves_with_its_letter() {
    let buffer = Buffer::new("e\u{301}x");
    assert_eq!(grapheme_right(&buffer, 0), 2);
    assert_eq!(grapheme_left(&buffer, 2), 0);
}

#[test]
fn a_zwj_family_is_one_step() {
    let buffer = Buffer::new("👨\u{200D}👩\u{200D}👧z");
    assert_eq!(grapheme_right(&buffer, 0), 5);
    assert_eq!(grapheme_left(&buffer, 5), 0);
}

#[test]
fn arabic_letters_step_one_character_each() {
    let buffer = Buffer::new("مرحبا");
    assert_eq!(grapheme_right(&buffer, 0), 1);
    assert_eq!(grapheme_right(&buffer, 4), 5);
    assert_eq!(grapheme_right(&buffer, 5), 5);
}

#[test]
fn moving_past_a_break_steps_onto_the_next_line() {
    let buffer = Buffer::new("a\nb");
    assert_eq!(grapheme_right(&buffer, 1), 2);
    assert_eq!(grapheme_left(&buffer, 2), 1);
    assert_eq!(grapheme_right(&buffer, 3), 3);
    assert_eq!(grapheme_left(&buffer, 0), 0);
}

#[test]
fn word_moves_stop_at_separators_and_word_ends() {
    let buffer = Buffer::new("foo.bar baz");
    assert_eq!(word_right(&buffer, 0), 3);
    assert_eq!(word_right(&buffer, 3), 7);
    assert_eq!(word_right(&buffer, 7), 11);
    assert_eq!(word_left(&buffer, 11), 8);
    assert_eq!(word_left(&buffer, 8), 4);
}

#[test]
fn word_moves_treat_arabic_letters_as_word_characters() {
    let buffer = Buffer::new("قال مرحبا");
    assert_eq!(word_right(&buffer, 0), 3);
    assert_eq!(word_left(&buffer, 9), 4);
}

#[test]
fn smart_home_goes_to_the_first_word_then_the_start() {
    let buffer = Buffer::new("   abc");
    assert_eq!(home(&buffer, 6), 3);
    assert_eq!(home(&buffer, 3), 0);
    assert_eq!(home(&buffer, 0), 3);
}

#[test]
fn vertical_moves_keep_the_goal_column_when_the_line_is_long_enough() {
    let buffer = Buffer::new("abcdef\nxy\nlonger");
    assert_eq!(
        vertical(&buffer, 3, 1, 3),
        9,
        "a short line clamps to its end"
    );
    assert_eq!(vertical(&buffer, 9, 1, 3), 13);
    assert_eq!(
        vertical(&buffer, 1, -1, 1),
        1,
        "the first line cannot go up"
    );
}

#[test]
fn word_at_picks_the_word_or_the_run_of_spaces() {
    let buffer = Buffer::new("foo bar");
    assert_eq!(word_at(&buffer, 5), Some(4..7));
    assert_eq!(word_at(&buffer, 3), Some(3..4));
    assert_eq!(word_at(&buffer, 7), Some(4..7));
    assert_eq!(word_at(&Buffer::new(""), 0), None);
}
