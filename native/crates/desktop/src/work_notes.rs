//! The names and links the person gave their tickets, kept in the settings file under `ticketNotes`.
//! What cannot be read stays in the file as it was.

use crate::external::is_web_url;
use serde_json::{json, Map, Value};

const KEY: &str = "ticketNotes";
const MAX_NOTES: usize = 2000;
const MAX_KEY: usize = 400;
const MAX_NAME: usize = 120;
const MAX_LINK: usize = 2000;

/// The person's own name and link for a ticket; either may be empty.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TicketNote {
    pub name: String,
    pub link: String,
}

/// The saved notes by ticket key.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TicketNotes {
    /// The entries as read, unreadable ones too.
    entries: Map<String, Value>,
    /// The whole value when it was not an object.
    other: Option<Value>,
}

/// Whether a saved link may be shown as a link: a web address of a sensible length.
pub fn is_ticket_link(value: &str) -> bool {
    value.len() <= MAX_LINK && is_web_url(value)
}

/// The link as typed, with `https://` added when it was left out.
pub fn normalize_ticket_link(value: &str) -> String {
    let link = value.trim();
    if link.is_empty() {
        return String::new();
    }
    let scheme = link.split_once(':').is_some_and(|(head, _)| {
        head.starts_with(|c: char| c.is_ascii_alphabetic())
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if scheme {
        link.to_string()
    } else {
        format!("https://{link}")
    }
}

impl TicketNotes {
    /// The note of a ticket, when it can be read and holds something.
    pub fn get(&self, key: &str) -> Option<(&str, &str)> {
        let entry = self.entries.get(key)?.as_object()?;
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let link = entry
            .get("link")
            .and_then(Value::as_str)
            .filter(|link| is_ticket_link(link))
            .unwrap_or("");
        (!name.is_empty() || !link.is_empty()).then_some((name, link))
    }

    /// New notes with `note` for `key`; an empty name and link removes it.
    pub fn set(&self, key: &str, note: &TicketNote) -> Result<TicketNotes, String> {
        let name: String = note.name.trim().chars().take(MAX_NAME).collect();
        let link = normalize_ticket_link(&note.link);
        if !link.is_empty() && !is_ticket_link(&link) {
            return Err("The link must be a web address (https://…).".to_string());
        }
        if self.other.is_some() {
            return Err(
                "The saved ticket names in the settings file cannot be read, so nothing was changed."
                    .to_string(),
            );
        }
        let mut entries = self.entries.clone();
        if name.is_empty() && link.is_empty() {
            entries.remove(key);
        } else if key.is_empty() || key.len() > MAX_KEY {
            return Err("This ticket cannot be named: its branch name is too long.".to_string());
        } else if !entries.contains_key(key) && entries.len() >= MAX_NOTES {
            return Err("Too many tickets have names. Clear one first.".to_string());
        } else {
            entries.insert(key.to_string(), json!({ "name": name, "link": link }));
        }
        Ok(TicketNotes {
            entries,
            other: None,
        })
    }

    pub(crate) fn parse(object: &Map<String, Value>, warnings: &mut Vec<String>) -> TicketNotes {
        match object.get(KEY) {
            None | Some(Value::Null) => TicketNotes::default(),
            Some(Value::Object(entries)) => TicketNotes {
                entries: entries.clone(),
                other: None,
            },
            Some(other) => {
                warnings.push("ticketNotes must be an object".into());
                TicketNotes {
                    entries: Map::new(),
                    other: Some(other.clone()),
                }
            }
        }
    }

    pub(crate) fn write(&self, object: &mut Map<String, Value>) {
        let value = match &self.other {
            Some(other) => other.clone(),
            None => Value::Object(self.entries.clone()),
        };
        object.insert(KEY.to_string(), value);
    }
}
