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
fn two_frames_come_back_in_order_then_a_clean_end() {
    let mut stream = encode(&json!({ "method": "one" }));
    stream.extend(encode(&json!({ "method": "two" })));
    let mut reader = Cursor::new(stream);
    assert_eq!(
        read_frame(&mut reader).expect("first"),
        Some(json!({ "method": "one" }))
    );
    assert_eq!(
        read_frame(&mut reader).expect("second"),
        Some(json!({ "method": "two" }))
    );
    assert_eq!(read_frame(&mut reader).expect("end"), None);
}

#[test]
fn header_name_is_case_insensitive_and_extra_headers_are_ignored() {
    let body = br#"{"ok":true}"#;
    let mut stream = format!(
        "content-type: application/vscode-jsonrpc\r\nCONTENT-LENGTH: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    stream.extend_from_slice(body);
    let mut reader = Cursor::new(stream);
    assert_eq!(
        read_frame(&mut reader).expect("read"),
        Some(json!({ "ok": true }))
    );
}

#[test]
fn a_message_without_content_length_is_refused() {
    let mut reader = Cursor::new(b"X-Other: 1\r\n\r\n{}".to_vec());
    assert!(read_frame(&mut reader).is_err());
}

#[test]
fn an_invalid_content_length_is_refused() {
    let mut reader = Cursor::new(b"Content-Length: many\r\n\r\n{}".to_vec());
    assert!(read_frame(&mut reader).is_err());
}

#[test]
fn a_body_cut_short_is_refused() {
    let mut reader = Cursor::new(b"Content-Length: 50\r\n\r\n{\"a\":1}".to_vec());
    assert!(read_frame(&mut reader).is_err());
}

#[test]
fn a_frame_over_the_limit_is_refused_before_reading_it() {
    let header = format!("Content-Length: {}\r\n\r\n", MAX_FRAME_BYTES + 1);
    let mut reader = Cursor::new(header.into_bytes());
    assert!(read_frame(&mut reader).is_err());
}

#[test]
fn invalid_json_body_is_refused() {
    let mut reader = Cursor::new(b"Content-Length: 3\r\n\r\n{x}".to_vec());
    assert!(read_frame(&mut reader).is_err());
}
