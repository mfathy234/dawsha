use dawsha_lsp::framing::{encode, read_frame, MAX_FRAME_BYTES};
use serde_json::json;
use std::io::Cursor;

#[test]
fn encoded_frame_reads_back_with_arabic_text() {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "result": "مرحبا بالعالم" });
    let frame = encode(&message);
    let text = String::from_utf8(frame.clone()).expect("utf8 header");
    let body_len = serde_json::to_vec(&message).expect("json").len();
    assert!(text.starts_with(&format!("Content-Length: {body_len}\r\n\r\n")));
    let mut reader = Cursor::new(frame);
    assert_eq!(read_frame(&mut reader).expect("read"), Some(message));
}

#[test]
fn a_frame_over_the_limit_is_refused_before_reading_it() {
    let header = format!("Content-Length: {}\r\n\r\n", MAX_FRAME_BYTES + 1);
    let mut reader = Cursor::new(header.into_bytes());
    assert!(read_frame(&mut reader).is_err());
}
