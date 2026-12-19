use dawsha_core::frame::{decode, encode, FrameError, HEADER_LEN, PROTOCOL_VERSION};

#[test]
fn round_trips_a_payload() {
    let bytes = encode(b"hello", 1024).unwrap();
    assert_eq!(bytes.len(), HEADER_LEN + 5);
    assert_eq!(bytes[0], PROTOCOL_VERSION);
    let (payload, used) = decode(&bytes, 1024).unwrap().unwrap();
    assert_eq!(payload, b"hello");
    assert_eq!(used, bytes.len());
}

#[test]
fn header_is_version_then_big_endian_u32_length() {
    let bytes = encode(&[7u8; 300], 1024).unwrap();
    assert_eq!(&bytes[1..5], &300u32.to_be_bytes());
}

#[test]
fn empty_payload_is_allowed() {
    let bytes = encode(b"", 16).unwrap();
    assert_eq!(
        decode(&bytes, 16).unwrap().unwrap(),
        (Vec::new(), HEADER_LEN)
    );
}

#[test]
fn encode_refuses_payload_over_limit() {
    assert_eq!(
        encode(&[0u8; 17], 16),
        Err(FrameError::TooLarge { len: 17, max: 16 })
    );
}

#[test]
fn partial_input_needs_more_bytes() {
    let bytes = encode(b"abcdef", 64).unwrap();
    assert_eq!(decode(&bytes[..3], 64), Ok(None));
    assert_eq!(decode(&bytes[..bytes.len() - 1], 64), Ok(None));
    assert_eq!(decode(&[], 64), Ok(None));
}

#[test]
fn decode_rejects_unknown_version() {
    let mut bytes = encode(b"x", 64).unwrap();
    bytes[0] = PROTOCOL_VERSION + 1;
    assert_eq!(
        decode(&bytes, 64),
        Err(FrameError::BadVersion(PROTOCOL_VERSION + 1))
    );
}

#[test]
fn decode_rejects_declared_length_over_limit_before_payload_arrives() {
    let mut header = vec![PROTOCOL_VERSION];
    header.extend_from_slice(&1_000_000u32.to_be_bytes());
    assert_eq!(
        decode(&header, 64),
        Err(FrameError::TooLarge {
            len: 1_000_000,
            max: 64
        })
    );
}

#[test]
fn decodes_only_the_first_frame_of_a_stream() {
    let mut stream = encode(b"one", 64).unwrap();
    let first = stream.len();
    stream.extend(encode(b"two", 64).unwrap());
    let (payload, used) = decode(&stream, 64).unwrap().unwrap();
    assert_eq!((payload.as_slice(), used), (&b"one"[..], first));
    let (payload, _) = decode(&stream[used..], 64).unwrap().unwrap();
    assert_eq!(payload, b"two");
}
