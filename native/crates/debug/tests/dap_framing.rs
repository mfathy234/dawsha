//! DAP wire framing: Content-Length messages, split and joined chunks, malformed input, and Windows-style path mapping.

mod common;

use dawsha_debug::dap::framing::{encode_message, FrameParser};
use dawsha_debug::dap::paths::{is_inside, to_absolute_path, to_repo_path};
use serde_json::json;

#[test]
fn encoded_message_has_content_length_header() {
    let bytes = encode_message(&json!({"seq": 1, "type": "request", "command": "initialize"}));
    let text = String::from_utf8(bytes).expect("utf8");
    let (header, body) = text.split_once("\r\n\r\n").expect("header separator");
    let length: usize = header
        .trim_start_matches("Content-Length: ")
        .parse()
        .expect("length");
    assert_eq!(length, body.len());
}

#[test]
fn parser_reads_two_messages_in_one_chunk() {
    let mut bytes = encode_message(&json!({"seq": 1}));
    bytes.extend(encode_message(&json!({"seq": 2})));
    let mut parser = FrameParser::new();
    let frames = parser.push(&bytes);
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[1].as_ref().expect("second frame")["seq"], 2);
}

#[test]
fn parser_joins_a_message_split_across_chunks() {
    let bytes = encode_message(&json!({"message": "مرحبا بالعالم"}));
    let mut parser = FrameParser::new();
    let mut frames = Vec::new();
    for piece in bytes.chunks(3) {
        frames.extend(parser.push(piece));
    }
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].as_ref().expect("frame")["message"],
        "مرحبا بالعالم"
    );
}

#[test]
fn parser_reports_empty_input_as_no_frames() {
    let mut parser = FrameParser::new();
    assert!(parser.push(&[]).is_empty());
}

#[test]
fn parser_reports_a_body_that_is_not_json() {
    let mut parser = FrameParser::new();
    let frames = parser.push(b"Content-Length: 5\r\n\r\nhello");
    assert_eq!(frames.len(), 1);
    assert!(frames[0].is_err());
}

#[test]
fn parser_reports_a_header_without_length() {
    let mut parser = FrameParser::new();
    let frames = parser.push(b"X-Other: 1\r\n\r\n{}");
    assert!(frames.iter().any(|frame| frame.is_err()));
}

#[test]
fn windows_paths_map_to_repo_relative_paths() {
    let root = r"C:\Users\dev\Project";
    assert_eq!(
        to_repo_path(root, r"C:\Users\dev\Project\src\app.cs"),
        "src/app.cs"
    );
    assert_eq!(
        to_repo_path(r"c:\users\DEV\project", r"C:\Users\dev\Project\src\app.cs"),
        "src/app.cs"
    );
    assert!(is_inside(root, r"C:\Users\dev\Project\src"));
    assert!(!is_inside(root, r"C:\Users\dev\Projectx\src"));
}

#[test]
fn repo_paths_map_back_to_absolute_paths() {
    assert_eq!(
        to_absolute_path(r"C:\Users\dev\Project", "src/app.cs"),
        r"C:\Users\dev\Project\src\app.cs"
    );
}

#[test]
fn arabic_folder_names_survive_path_mapping() {
    let root = r"C:\Users\dev\مشروع";
    assert_eq!(to_repo_path(root, r"C:\Users\dev\مشروع\ملف.py"), "ملف.py");
}
