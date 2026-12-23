//! DAP wire framing: Content-Length messages, split and joined chunks, malformed input, and Windows-style path mapping.

use dawsha_debug::dap::framing::{encode_message, FrameParser};
use dawsha_debug::dap::paths::{is_inside, to_repo_path};
use serde_json::json;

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
