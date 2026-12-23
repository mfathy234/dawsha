use dawsha_terminal::keys::{encode_key, Key, Mods};

const NONE: Mods = Mods {
    ctrl: false,
    alt: false,
    shift: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    alt: false,
    shift: false,
};
const SHIFT: Mods = Mods {
    ctrl: false,
    alt: false,
    shift: true,
};

#[test]
fn control_keys() {
    assert_eq!(encode_key(Key::Enter, NONE), b"\r".to_vec());
    assert_eq!(encode_key(Key::Backspace, NONE), vec![0x7f]);
    assert_eq!(encode_key(Key::Tab, NONE), b"\t".to_vec());
    assert_eq!(encode_key(Key::Tab, SHIFT), b"\x1b[Z".to_vec());
    assert_eq!(encode_key(Key::Escape, NONE), vec![0x1b]);
}

#[test]
fn ctrl_letters_map_to_c0_codes() {
    assert_eq!(encode_key(Key::Char('c'), CTRL), vec![3]);
    assert_eq!(encode_key(Key::Char('C'), CTRL), vec![3]);
    assert_eq!(encode_key(Key::Char('a'), CTRL), vec![1]);
    assert_eq!(encode_key(Key::Char('z'), CTRL), vec![26]);
    assert_eq!(encode_key(Key::Char('['), CTRL), vec![0x1b]);
    assert_eq!(encode_key(Key::Char(' '), CTRL), vec![0]);
}

#[test]
fn arrows_and_navigation() {
    assert_eq!(encode_key(Key::Up, NONE), b"\x1b[A".to_vec());
    assert_eq!(encode_key(Key::Down, NONE), b"\x1b[B".to_vec());
    assert_eq!(encode_key(Key::Right, NONE), b"\x1b[C".to_vec());
    assert_eq!(encode_key(Key::Left, NONE), b"\x1b[D".to_vec());
    assert_eq!(encode_key(Key::Home, NONE), b"\x1b[H".to_vec());
    assert_eq!(encode_key(Key::End, NONE), b"\x1b[F".to_vec());
    assert_eq!(encode_key(Key::PageUp, NONE), b"\x1b[5~".to_vec());
    assert_eq!(encode_key(Key::PageDown, NONE), b"\x1b[6~".to_vec());
    assert_eq!(encode_key(Key::Insert, NONE), b"\x1b[2~".to_vec());
    assert_eq!(encode_key(Key::Delete, NONE), b"\x1b[3~".to_vec());
}
