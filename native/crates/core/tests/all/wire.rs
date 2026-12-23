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
