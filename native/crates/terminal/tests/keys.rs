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
const ALT: Mods = Mods {
    ctrl: false,
    alt: true,
    shift: false,
};
const SHIFT: Mods = Mods {
    ctrl: false,
    alt: false,
    shift: true,
};

#[test]
fn printable_characters_are_utf8() {
    assert_eq!(encode_key(Key::Char('a'), NONE), b"a".to_vec());
    assert_eq!(encode_key(Key::Char('م'), NONE), "م".as_bytes().to_vec());
    assert_eq!(encode_key(Key::Char('A'), SHIFT), b"A".to_vec());
}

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
fn alt_prefixes_escape() {
    assert_eq!(encode_key(Key::Char('x'), ALT), b"\x1bx".to_vec());
    assert_eq!(encode_key(Key::Enter, ALT), b"\x1b\r".to_vec());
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

#[test]
fn modified_arrows_use_the_xterm_parameter() {
    assert_eq!(encode_key(Key::Left, CTRL), b"\x1b[1;5D".to_vec());
    assert_eq!(encode_key(Key::Right, SHIFT), b"\x1b[1;2C".to_vec());
    assert_eq!(encode_key(Key::Up, ALT), b"\x1b[1;3A".to_vec());
    assert_eq!(encode_key(Key::Delete, CTRL), b"\x1b[3;5~".to_vec());
}

#[test]
fn function_keys() {
    assert_eq!(encode_key(Key::F(1), NONE), b"\x1bOP".to_vec());
    assert_eq!(encode_key(Key::F(4), NONE), b"\x1bOS".to_vec());
    assert_eq!(encode_key(Key::F(5), NONE), b"\x1b[15~".to_vec());
    assert_eq!(encode_key(Key::F(12), NONE), b"\x1b[24~".to_vec());
    assert_eq!(encode_key(Key::F(13), NONE), Vec::<u8>::new());
}
