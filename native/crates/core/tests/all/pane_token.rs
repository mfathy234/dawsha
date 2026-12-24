//! The pane secret travels in its own message and never shows in debug text; a pane's history tail can be asked for.

use dawsha_core::ids::SessionId;
use dawsha_core::message::{decode, encode, Message, MouseInput, MouseKind, MouseMode};
use dawsha_core::pane_token::PaneToken;

fn message() -> Message {
    Message::PaneToken {
        session: SessionId(7),
        token: PaneToken::new([0xAB; 32]),
    }
}

#[test]
fn debug_text_never_holds_the_secret() {
    let printed = format!("{:?} {:#?}", message(), PaneToken::new([0xAB; 32]));
    assert!(!printed.to_lowercase().contains("abab"), "{printed}");
    assert!(!printed.contains("171"), "{printed}");
    assert_eq!(PaneToken::new([0xAB; 32]).hex(), "ab".repeat(32));
}

#[test]
fn tail_and_paste_messages_are_tags_29_to_31() {
    for (tag, message) in [
        (
            29,
            Message::ReadTail {
                session: SessionId(2),
                lines: 40,
                request: 9,
            },
        ),
        (
            30,
            Message::Tail {
                request: 9,
                text: "مرحبا\nline".into(),
            },
        ),
        (
            31,
            Message::PasteText {
                session: SessionId(2),
                text: "one\ntwo".into(),
            },
        ),
        (
            39,
            Message::MouseMode {
                session: SessionId(2),
                mode: MouseMode::Motion,
            },
        ),
        (
            40,
            Message::Mouse {
                session: SessionId(2),
                input: MouseInput {
                    kind: MouseKind::Wheel(-3),
                    col: 211,
                    row: 40,
                    modifiers: 16,
                },
            },
        ),
    ] {
        let bytes = encode(&message);
        assert_eq!(bytes.first(), Some(&tag));
        assert_eq!(decode(&bytes), Ok(message));
    }
}
