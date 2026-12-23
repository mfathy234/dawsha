//! Image sequences are untrusted output: whatever they hold, nothing grows past the limits or panics.

use dawsha_terminal::images::{decode_sixel, Scanner};
use dawsha_terminal::screen::Screen;

#[test]
fn oversized_and_broken_images_are_dropped() {
    for data in [
        &b"\"1;1;5000;5000~"[..],
        b"!999999999~",
        b"\"1;1;4096;4096~",
        b"#999999999999999999999;2;999;999;999~",
        b"",
    ] {
        assert!(decode_sixel(data).is_none());
    }
    assert!(!Scanner::default().feed(b"\x1bPq~~\x1b\\").is_empty());
    assert!(Scanner::default().feed(b"\x1bPq~~\x1b]0;t\x07").is_empty());

    let mut screen = Screen::new(20, 5);
    screen.set_images(Some((10, 20)));
    screen.feed(b"\x1b]1337;File=inline=0:aGk=\x07\x1b]1337;File=inline=1:%%%\x07");
    screen.feed(b"\x1bPq\"1;1;9999;9999~\x1b\\");
    assert!(screen.pictures().next().is_none());
    screen.feed(b"\x1bPq#0~~~\x1b");
    screen.feed(b"\\");
    assert_eq!(screen.pictures().count(), 1);
}
