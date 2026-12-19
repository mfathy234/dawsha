use dawsha_core::wire::{Reader, WireError, Writer};

#[test]
fn round_trips_every_type() {
    let mut w = Writer::new();
    w.u8(7);
    w.u16(0x1234);
    w.u32(0xdead_beef);
    w.u64(u64::MAX);
    w.bytes(b"\x00\x01");
    w.str("مرحبا");
    w.bool(true);
    let buf = w.finish();
    let mut r = Reader::new(&buf);
    assert_eq!(r.u8(), Ok(7));
    assert_eq!(r.u16(), Ok(0x1234));
    assert_eq!(r.u32(), Ok(0xdead_beef));
    assert_eq!(r.u64(), Ok(u64::MAX));
    assert_eq!(r.bytes(), Ok(&b"\x00\x01"[..]));
    assert_eq!(r.str(), Ok("مرحبا"));
    assert_eq!(r.bool(), Ok(true));
    assert!(r.is_empty());
    assert_eq!(r.finish(), Ok(()));
}

#[test]
fn integers_are_big_endian_and_bytes_are_u32_length_prefixed() {
    let mut w = Writer::new();
    w.u16(1);
    w.bytes(b"ab");
    assert_eq!(w.finish(), vec![0, 1, 0, 0, 0, 2, b'a', b'b']);
}

#[test]
fn truncated_input_is_an_error_not_a_panic() {
    assert_eq!(Reader::new(&[1]).u16(), Err(WireError::Truncated));
    assert_eq!(
        Reader::new(&[0, 0, 0, 5, b'a']).bytes(),
        Err(WireError::Truncated)
    );
    assert_eq!(Reader::new(&[]).u8(), Err(WireError::Truncated));
}

#[test]
fn invalid_utf8_and_bool_are_rejected() {
    assert_eq!(
        Reader::new(&[0, 0, 0, 1, 0xff]).str(),
        Err(WireError::BadUtf8)
    );
    assert_eq!(Reader::new(&[2]).bool(), Err(WireError::BadValue));
}

#[test]
fn finish_reports_trailing_bytes() {
    let mut r = Reader::new(&[1, 2]);
    r.u8().unwrap();
    assert_eq!(r.finish(), Err(WireError::Trailing(1)));
}

#[test]
fn a_failed_read_does_not_consume_input() {
    let mut r = Reader::new(&[0, 0, 0, 9, 1]);
    assert_eq!(r.bytes(), Err(WireError::Truncated));
    assert_eq!(r.u8(), Ok(0));
}
