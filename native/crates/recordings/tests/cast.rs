use dawsha_recordings::cast::{
    decode_utf8, event_line, header_line, resize_data, seconds_text, Marker,
};

fn parse(line: &str) -> serde_json::Value {
    serde_json::from_str(line.trim_end()).expect("valid JSON line")
}

#[test]
fn header_line_has_the_asciicast_v2_fields() {
    let line = header_line(100, 30, 1_760_000_000_123, "Add retry");
    assert!(line.ends_with('\n'));
    let header = parse(&line);
    assert_eq!(header["version"], 2);
    assert_eq!(header["width"], 100);
    assert_eq!(header["height"], 30);
    assert_eq!(header["timestamp"], 1_760_000_000);
    assert_eq!(header["title"], "Add retry");
    assert_eq!(header["env"]["TERM"], "xterm-256color");
}

#[test]
fn seconds_are_written_like_javascript_numbers() {
    assert_eq!(seconds_text(0), "0");
    assert_eq!(seconds_text(1), "0.001");
    assert_eq!(seconds_text(1500), "1.5");
    assert_eq!(seconds_text(2000), "2");
    assert_eq!(seconds_text(61_250), "61.25");
}

#[test]
fn event_lines_are_timestamp_kind_and_data() {
    let line = event_line(1500, 'o', "hello\r\n");
    assert_eq!(line, "[1.5,\"o\",\"hello\\r\\n\"]\n");
    let parsed = parse(&event_line(250, 'm', "prompt"));
    assert_eq!(parsed, serde_json::json!([0.25, "m", "prompt"]));
}

#[test]
fn event_data_keeps_arabic_and_escapes_quotes_and_controls() {
    let data = "مرحبا \"quoted\" \u{1b}[31m";
    let parsed = parse(&event_line(0, 'o', data));
    assert_eq!(parsed[2], data);
}

#[test]
fn resize_and_marker_names_match_the_electron_format() {
    assert_eq!(resize_data(120, 40), "120x40");
    assert_eq!(Marker::Prompt.as_str(), "prompt");
    assert_eq!(Marker::Permission.as_str(), "permission");
    assert_eq!(Marker::Exit.as_str(), "exit");
    assert_eq!(Marker::Paused.as_str(), "paused");
    assert_eq!(Marker::Resumed.as_str(), "resumed");
    assert_eq!(Marker::Truncated.as_str(), "truncated");
}

#[test]
fn utf8_split_across_chunks_is_joined_not_replaced() {
    let mut carry = Vec::new();
    let bytes = "مرحبا".as_bytes();
    let (first, second) = bytes.split_at(3);
    assert_eq!(decode_utf8(&mut carry, first), "م");
    assert_eq!(decode_utf8(&mut carry, second), "رحبا");
    assert!(carry.is_empty());
}

#[test]
fn invalid_utf8_becomes_replacement_characters() {
    let mut carry = Vec::new();
    assert_eq!(decode_utf8(&mut carry, b"ok\xff!"), "ok\u{fffd}!");
    assert!(carry.is_empty());
}
