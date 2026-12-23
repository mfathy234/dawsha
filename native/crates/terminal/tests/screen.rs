use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::Cursor;
use dawsha_terminal::screen::Screen;

#[test]
fn plain_text_and_newlines() {
    let mut s = Screen::new(20, 5);
    s.feed(b"hello\r\nworld");
    assert_eq!(s.lines(), vec!["hello", "world"]);
    assert_eq!(s.cursor(), Cursor { row: 1, col: 5 });
}

#[test]
fn blank_screen_has_no_lines() {
    let s = Screen::new(10, 3);
    assert_eq!(s.lines(), Vec::<String>::new());
    assert_eq!(s.cursor(), Cursor { row: 0, col: 0 });
    assert_eq!(s.size(), (10, 3));
}

#[test]
fn utf8_split_across_feeds_is_joined() {
    let bytes = "مر".as_bytes();
    let mut s = Screen::new(20, 3);
    s.feed(&bytes[..3]);
    s.feed(&bytes[3..]);
    assert_eq!(s.lines(), vec!["مر"]);
}

#[test]
fn wide_characters_take_two_cells_but_appear_once() {
    let mut s = Screen::new(20, 3);
    s.feed("你好".as_bytes());
    assert_eq!(s.lines(), vec!["你好"]);
    assert_eq!(s.cursor(), Cursor { row: 0, col: 4 });
}

#[test]
fn combining_marks_stay_with_their_base() {
    let mut s = Screen::new(20, 3);
    s.feed("e\u{301}x".as_bytes());
    assert_eq!(s.lines(), vec!["e\u{301}x"]);
    assert_eq!(s.cursor(), Cursor { row: 0, col: 2 });
}

#[test]
fn trailing_spaces_are_trimmed() {
    let mut s = Screen::new(20, 3);
    s.feed(b"ab   \r\n");
    assert_eq!(s.lines(), vec!["ab"]);
}

#[test]
fn resize_changes_size() {
    let mut s = Screen::new(20, 5);
    s.resize(10, 3);
    assert_eq!(s.size(), (10, 3));
    s.feed(b"abcdefghijkl");
    assert_eq!(s.lines(), vec!["abcdefghij", "kl"]);
}

#[test]
fn snapshot_pads_lines_to_the_row_count() {
    let mut s = Screen::new(8, 3);
    s.feed(b"hi");
    let snap = s.snapshot(SessionId(5), 2, 9);
    assert_eq!(snap.lines, vec!["hi", "", ""]);
    assert_eq!(
        (
            snap.session,
            snap.generation,
            snap.seq,
            snap.cols,
            snap.rows
        ),
        (SessionId(5), 2, 9, 8, 3)
    );
    assert_eq!(snap.cursor, Cursor { row: 0, col: 2 });
}

#[test]
fn answers_a_cursor_position_query() {
    // Windows' console host sends ESC[6n at start and waits for this answer before any output.
    let mut s = Screen::new(80, 24);
    s.feed(b"ab\x1b[6n");
    assert_eq!(s.take_replies(), b"\x1b[1;3R".to_vec());
    assert!(s.take_replies().is_empty());
}

#[test]
fn scrolls_back_into_history_and_returns() {
    let mut s = Screen::new(20, 3);
    s.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
    assert_eq!(s.lines(), vec!["three", "four", "five"]);
    s.scroll(2);
    assert_eq!(s.display_offset(), 2);
    assert_eq!(s.lines(), vec!["one", "two", "three"]);
    assert!(s.cursor().row < 3);
    s.scroll(99);
    assert_eq!(s.display_offset(), 2, "cannot scroll past the oldest line");
    s.scroll(-1);
    assert_eq!(s.lines(), vec!["two", "three", "four"]);
    s.scroll_to_bottom();
    assert_eq!(s.display_offset(), 0);
    assert_eq!(s.lines(), vec!["three", "four", "five"]);
}

#[test]
fn colours_and_attributes_become_style_runs() {
    use dawsha_core::style::{look_at, Color, BOLD, INVERSE};
    let mut s = Screen::new(30, 3);
    s.feed(b"plain \x1b[31mred\x1b[0m \x1b[1;38;2;1;2;3mrgb\x1b[0m \x1b[7m inv \x1b[0m");
    let styles = s.styles();
    let row = &styles[0];
    assert_eq!(look_at(row, 0).fg, Color::Default);
    assert_eq!(look_at(row, 6).fg, Color::Indexed(1));
    assert_eq!(look_at(row, 8).fg, Color::Indexed(1));
    assert_eq!(look_at(row, 9).fg, Color::Default);
    let rgb = look_at(row, 10);
    assert_eq!(rgb.fg, Color::Rgb(1, 2, 3));
    assert_eq!(rgb.flags & BOLD, BOLD);
    assert_eq!(look_at(row, 14).flags & INVERSE, INVERSE);
    assert_eq!(
        look_at(row, 18).flags & INVERSE,
        INVERSE,
        "a coloured trailing space keeps its look"
    );
    assert_eq!(look_at(row, 19).flags, 0);
}

#[test]
fn style_runs_count_characters_like_the_text() {
    use dawsha_core::style::{look_at, Color};
    let mut s = Screen::new(20, 2);
    // A wide character takes two cells but is one character of text.
    s.feed("中\x1b[32mgo\x1b[0m".as_bytes());
    assert_eq!(s.lines()[0], "中go");
    let row = &s.styles()[0];
    assert_eq!(look_at(row, 0).fg, Color::Default);
    assert_eq!(look_at(row, 1).fg, Color::Indexed(2));
    assert_eq!(look_at(row, 2).fg, Color::Indexed(2));
}

#[test]
fn several_lines_go_as_one_bracketed_paste_only_when_the_program_asked() {
    use dawsha_terminal::screen::insertion_bytes;
    assert_eq!(insertion_bytes("one", true), b"one");
    assert_eq!(
        insertion_bytes("one\r\ntwo\nthree", true),
        b"\x1b[200~one\rtwo\rthree\x1b[201~"
    );
    assert_eq!(insertion_bytes("one\n\n  two  \n", false), b"one two");
}

#[test]
fn an_escape_inside_the_text_never_ends_the_paste() {
    use dawsha_terminal::screen::insertion_bytes;
    let bytes = insertion_bytes("a\x1b[201~\u{9b}201~b\nrm\x03", true);
    let text = String::from_utf8(bytes).expect("utf-8");
    assert_eq!(text, "\x1b[200~a[201~201~b\rrm\x1b[201~");
}

#[test]
fn a_prompt_for_a_program_without_bracketed_paste_can_never_press_enter() {
    use dawsha_terminal::screen::insertion_bytes;
    let prompt = "About:\r\n\n```\n\tif x {\r\t\ty();\n}\n```\n\n";
    assert_eq!(
        insertion_bytes(prompt, false),
        b"About: ``` if x { y(); } ```"
    );
    assert!(insertion_bytes(prompt, true)
        .windows(4)
        .any(|w| w == b"\r\t\ty"));
}

#[test]
fn the_screen_says_whether_the_program_asked_for_bracketed_paste() {
    let mut s = Screen::new(20, 3);
    assert!(!s.bracketed_paste());
    s.feed(b"\x1b[?2004h");
    assert!(s.bracketed_paste());
    s.feed(b"\x1b[?2004l");
    assert!(!s.bracketed_paste());
}

#[test]
fn clearing_the_history_keeps_the_screen() {
    let mut s = Screen::new(10, 3);
    s.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
    let (before, top, _) = s.history();
    assert_eq!(top, 2);
    s.clear_history();
    let (rows, top, offset) = s.history();
    assert_eq!((top, offset), (0, 0));
    let text = |rows: &[dawsha_core::message::HistoryRow]| {
        rows.iter().map(|row| row.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(text(&rows), text(&before[2..]));
}

#[test]
fn a_bracketed_paste_is_one_paste_that_its_text_cannot_close() {
    use dawsha_terminal::screen::paste_bytes;
    assert_eq!(
        paste_bytes("one\r\ntwo\nthree", true),
        b"\x1b[200~one\rtwo\rthree\x1b[201~"
    );
    assert_eq!(
        paste_bytes("a\x1b[20\x1b[201~1~\u{9b}201~b", true),
        b"\x1b[200~a[20[201~1~201~b\x1b[201~"
    );
    assert_eq!(paste_bytes("one\ntwo", false), b"one\rtwo");
}
