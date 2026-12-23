//! The saved ticket names and links are not lost, and only web links are kept as links.

use dawsha_desktop::settings::{parse, to_json};
use dawsha_desktop::work_notes::TicketNote;
use serde_json::{json, Value};

fn note(name: &str, link: &str) -> TicketNote {
    TicketNote {
        name: name.into(),
        link: link.into(),
    }
}

fn saved(settings: &dawsha_desktop::settings::Settings) -> Value {
    serde_json::from_str::<Value>(&to_json(settings)).unwrap()["ticketNotes"].clone()
}

#[test]
fn entries_that_cannot_be_read_stay_in_the_file_when_another_ticket_is_named() {
    let file = json!({ "ticketNotes": { "a": 5, "b": { "name": "B", "link": "file:///c:/x" } } });
    let (mut settings, _) = parse(&file.to_string());
    assert_eq!(settings.ticket_notes.get("a"), None);
    assert_eq!(settings.ticket_notes.get("b"), Some(("B", "")));
    settings.ticket_notes = settings
        .ticket_notes
        .set("c", &note(" C ", "example.test/1"))
        .unwrap();
    let after = saved(&settings);
    assert_eq!(after["a"], json!(5));
    assert_eq!(after["b"]["link"], json!("file:///c:/x"));
    assert_eq!(
        after["c"],
        json!({ "name": "C", "link": "https://example.test/1" })
    );
}

#[test]
fn a_value_of_the_wrong_shape_is_never_replaced() {
    let (settings, warnings) = parse(&json!({ "ticketNotes": ["keep me"] }).to_string());
    assert!(!warnings.is_empty());
    assert!(settings.ticket_notes.set("a", &note("A", "")).is_err());
    assert_eq!(saved(&settings), json!(["keep me"]));
}

#[test]
fn only_web_links_are_saved() {
    let (settings, _) = parse("{}");
    for link in ["javascript:alert(1)", "file:///c:/secret", "ftp://host/x"] {
        assert!(settings.ticket_notes.set("a", &note("", link)).is_err());
    }
}
