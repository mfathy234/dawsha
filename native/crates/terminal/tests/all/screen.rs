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

/// Fourteen lines on a screen of six, then the drawing is redrawn two lines long as an agent does: up, erase, write.
fn shorter_drawing(fill: bool) -> Screen {
    let mut s = Screen::new(20, 6);
    if fill {
        s.fill_blank_rows();
    }
    s.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n10\r\n11\r\n12\r\n13\r\n14");
    s.feed(b"\x1b[5A\r\x1b[Jprompt\r\nfooter");
    s
}

#[test]
fn a_shorter_drawing_is_filled_from_history() {
    let mut s = shorter_drawing(true);
    assert_eq!(s.lines(), ["5", "6", "7", "8", "prompt", "footer"]);
    assert_eq!(s.cursor(), Cursor { row: 5, col: 6 });
    assert_eq!(s.display_offset(), 0);
    let (rows, top, offset) = s.history();
    assert_eq!((rows[top as usize].text.as_str(), offset), ("5", 0));

    s.scroll(1);
    assert_eq!(s.display_offset(), 5);
    assert_eq!(s.lines()[5], "prompt", "no view ends in blank rows");
    s.scroll(-1);
    assert_eq!(s.display_offset(), 0);
    assert_eq!(s.lines()[5], "footer");
}

#[test]
fn a_shell_and_a_full_screen_program_keep_their_blank_rows() {
    let shell = shorter_drawing(false);
    assert_eq!(shell.lines().last().map(String::as_str), Some("footer"));
    assert_eq!(shell.cursor().row, 1);

    let mut full = shorter_drawing(true);
    full.feed(b"\x1b[?1049h\x1b[Hvim");
    assert_eq!(full.lines(), ["vim"]);
}

/// What the Windows console sends after growing: its own screen from the top, blank rows and all.
#[test]
fn growing_loses_no_line_and_leaves_no_blank_view() {
    let mut s = Screen::new(20, 6);
    s.fill_blank_rows();
    let numbers: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
    s.feed(numbers.join("\r\n").as_bytes());
    s.resize(20, 12);
    let mut repaint = String::from("\x1b[H");
    for line in &numbers[24..] {
        repaint += &format!("{line}\x1b[K\r\n");
    }
    repaint += &"\x1b[K\r\n".repeat(5);
    repaint += "\x1b[K\x1b[6;3H";
    s.feed(repaint.as_bytes());
    assert_eq!(s.tail(100), numbers.join("\n"));
    assert_eq!(s.lines(), numbers[18..]);
    assert_eq!(s.cursor(), Cursor { row: 11, col: 2 });
}

/// Six two-row lines and a prompt in five rows of ten, then the console's repaint at the new width.
#[test]
fn a_new_width_loses_no_line_and_repeats_none() {
    let line = |n: u32| format!("line {n} abcdefgh");
    let mut wide = Screen::new(10, 5);
    for n in 1..=6 {
        wide.feed(format!("{}\r\n", line(n)).as_bytes());
    }
    wide.feed(b"end");
    wide.resize(20, 5);
    wide.feed(format!("\x1b[H{}\x1b[K\r\n{}\x1b[K\r\nend\x1b[K", line(5), line(6)).as_bytes());
    let all: Vec<String> = (1..=6).map(line).chain(["end".to_string()]).collect();
    assert_eq!(wide.tail(100), all.join("\n"));

    let mut narrow = Screen::new(20, 4);
    narrow.feed(all.join("\r\n").as_bytes());
    narrow.resize(10, 9);
    narrow.feed(b"\x1b[Hline 4 abc\r\ndefgh");
    let text = narrow.tail(100).replace('\n', "");
    assert_eq!(text.matches("line 4").count(), 1, "{text}");
    assert!(text.contains("line 3") && text.contains("line 5"));
}

#[test]
fn rows_kept_by_revision_match_a_fresh_read_after_every_change() {
    let mut screen = Screen::new(20, 4);
    let mut kept = (screen.lines_and_styles(), screen.cursor());
    let mut seen = screen.revision();
    let changes: [fn(&mut Screen); 9] = [
        |s| s.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix"),
        |s| s.feed(b"\x1b[31m red\x1b[0m"),
        |s| s.feed(b"\x1b[1;1H"),
        |s| s.scroll(2),
        |s| s.scroll_to_bottom(),
        |s| s.resize(10, 3),
        |s| s.feed(b"\x1b[2J"),
        |s| s.fill_blank_rows(),
        |s| s.clear_history(),
    ];
    for change in changes {
        change(&mut screen);
        if screen.revision() != seen {
            seen = screen.revision();
            kept = (screen.lines_and_styles(), screen.cursor());
        }
        assert_eq!(kept.0 .0, screen.lines());
        assert_eq!(kept.0 .1, screen.styles());
        assert_eq!(kept.1, screen.cursor());
    }
    let untouched = screen.revision();
    let _ = (screen.lines_and_styles(), screen.history(), screen.tail(5));
    assert_eq!(screen.revision(), untouched);
}
