//! A program that asks for the mouse is told about clicks, drags and the wheel; one that did not gets nothing.

use dawsha_core::message::{MouseInput, MouseKind, MouseMode};
use dawsha_terminal::screen::Screen;

fn at(kind: MouseKind) -> MouseInput {
    MouseInput {
        kind,
        col: 4,
        row: 2,
        modifiers: 0,
    }
}

#[test]
fn the_program_reads_only_the_mouse_it_asked_for() {
    let mut screen = Screen::new(80, 24);
    let said = |screen: &Screen, kind| String::from_utf8(screen.mouse_report(&at(kind))).unwrap();
    assert_eq!(screen.mouse_mode(), MouseMode::Off);
    for kind in [MouseKind::Press, MouseKind::Wheel(1)] {
        assert_eq!(said(&screen, kind), "");
    }

    // A full screen without a mouse, such as a pager: the wheel is arrow keys and a click is nothing.
    screen.feed(b"\x1b[?1049h");
    assert_eq!(screen.mouse_mode(), MouseMode::WheelKeys);
    assert_eq!(said(&screen, MouseKind::Wheel(-1)), "\x1b[B\x1b[B\x1b[B");
    assert_eq!(said(&screen, MouseKind::Press), "");

    screen.feed(b"\x1b[?1000h\x1b[?1002h\x1b[?1006h");
    assert_eq!(screen.mouse_mode(), MouseMode::Drag);
    assert_eq!(said(&screen, MouseKind::Press), "\x1b[<0;5;3M");
    assert_eq!(said(&screen, MouseKind::Drag), "\x1b[<32;5;3M");
    assert_eq!(said(&screen, MouseKind::Release), "\x1b[<0;5;3m");
    assert_eq!(said(&screen, MouseKind::Move), "");
    assert_eq!(
        said(&screen, MouseKind::Wheel(2)),
        "\x1b[<64;5;3M".repeat(2)
    );

    screen.feed(b"\x1b[?1006l");
    assert_eq!(said(&screen, MouseKind::Press), "\x1b[M %#");
}
