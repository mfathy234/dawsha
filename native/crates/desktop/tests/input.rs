use dawsha_desktop::input::{bytes_for, is_paste, paste_bytes};
use iced::keyboard::{key::Named, key::Physical, Event, Key, Location, Modifiers};

fn press(key: Key, modifiers: Modifiers, text: Option<&str>) -> Event {
    Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Unidentified(iced::keyboard::key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers,
        text: text.map(Into::into),
        repeat: false,
    }
}

#[test]
fn ctrl_v_and_shift_insert_paste() {
    assert!(is_paste(&press(
        Key::Character("v".into()),
        Modifiers::CTRL,
        None
    )));
    assert!(is_paste(&press(
        Key::Character("V".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
        None
    )));
    assert!(is_paste(&press(
        Key::Named(Named::Insert),
        Modifiers::SHIFT,
        None
    )));
    assert!(!is_paste(&press(
        Key::Character("v".into()),
        Modifiers::empty(),
        Some("v")
    )));
}

#[test]
fn pasted_line_breaks_become_enter() {
    assert_eq!(paste_bytes("a\r\nb\nc"), b"a\rb\rc".to_vec());
}

#[test]
fn a_pasted_end_of_paste_marker_is_removed() {
    assert_eq!(paste_bytes("a\x1b[201~b"), b"ab".to_vec());
}

#[test]
fn arabic_text_is_sent_as_utf8() {
    let e = press(Key::Character("م".into()), Modifiers::empty(), Some("م"));
    assert_eq!(bytes_for(&e), Some("م".as_bytes().to_vec()));
}

#[test]
fn enter_and_ctrl_c() {
    assert_eq!(
        bytes_for(&press(
            Key::Named(Named::Enter),
            Modifiers::empty(),
            Some("\r")
        )),
        Some(b"\r".to_vec())
    );
    assert_eq!(
        bytes_for(&press(Key::Character("c".into()), Modifiers::CTRL, None)),
        Some(vec![3])
    );
}
