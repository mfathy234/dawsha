use dawsha_desktop::input::{bytes_for, is_paste, meant};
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

#[cfg(target_os = "macos")]
#[test]
fn command_keys_never_reach_the_terminal() {
    let command = Modifiers::CTRL | Modifiers::LOGO;
    assert_eq!(
        bytes_for(&press(Key::Character("c".into()), command, None)),
        None
    );
    assert_eq!(
        bytes_for(&press(Key::Character("a".into()), command, Some("a"))),
        None
    );
    assert!(is_paste(&press(Key::Character("v".into()), command, None)));
}

#[test]
fn shift_enter_is_a_new_line() {
    let e = press(Key::Named(Named::Enter), Modifiers::SHIFT, Some("\r"));
    assert_eq!(bytes_for(&e), Some(b"\x1b\r".to_vec()));
}

#[test]
fn a_numpad_digit_is_typed_and_not_taken_for_the_keys_other_half() {
    let numpad = |modified: Key, text: Option<&str>| Event::KeyPressed {
        key: Key::Named(Named::End),
        modified_key: modified,
        physical_key: Physical::Code(iced::keyboard::key::Code::Numpad1),
        location: Location::Numpad,
        modifiers: Modifiers::empty(),
        text: text.map(Into::into),
        repeat: false,
    };
    let on = numpad(Key::Character("1".into()), Some("1"));
    assert_eq!(bytes_for(&meant(on)), Some(b"1".to_vec()));
    let off = numpad(Key::Named(Named::End), None);
    assert_eq!(bytes_for(&meant(off)), Some(b"\x1b[F".to_vec()));
}
