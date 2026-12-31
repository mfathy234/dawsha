//! Half-written messages saved only when a person parks them.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FILE_VERSION: u64 = 1;
/// The newest drafts kept for one conversation.
pub const MAX_PARKED: usize = 20;

/// A message the person explicitly parked, with files that are still available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParkedMessage {
    pub id: String,
    pub text: String,
    pub attachments: Vec<PathBuf>,
    /// Quoted replies carried with this draft.
    pub quotes: Vec<crate::quotes::QuoteDraft>,
    pub missing_attachments: Vec<String>,
    pub parked_at: u64,
}

fn safe_key(key: &str) -> bool {
    key.len() <= 256
        && (key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            || matches!(key.split_once(':'), Some((agent, id))
                if matches!(agent, "claude" | "codex" | "agy")
                    && !id.is_empty()
                    && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))))
}

fn file(folder: &Path, key: &str) -> Result<PathBuf, String> {
    if !safe_key(key) {
        return Err("That conversation key is not valid.".into());
    }
    Ok(folder.join(format!("parked-{}.json", key.replace(':', "-"))))
}

/// Saves a draft after an explicit park action and keeps up to twenty.
pub fn park(
    folder: &Path,
    conversation: &str,
    text: &str,
    attachments: &[PathBuf],
    parked_at: u64,
) -> Result<ParkedMessage, String> {
    park_with_quotes(folder, conversation, text, attachments, &[], parked_at)
}

/// Saves a draft and its quoted replies after an explicit park action.
pub fn park_with_quotes(
    folder: &Path,
    conversation: &str,
    text: &str,
    attachments: &[PathBuf],
    quotes: &[crate::quotes::QuoteDraft],
    parked_at: u64,
) -> Result<ParkedMessage, String> {
    if text.trim().is_empty() && attachments.is_empty() && quotes.is_empty() {
        return Err("Add a message or a file before parking it.".into());
    }
    let mut entries = read(folder, conversation)?;
    if entries.len() >= MAX_PARKED {
        return Err(
            "There are already twenty parked messages. Remove one before adding another.".into(),
        );
    }
    for path in attachments {
        if !dawsha_core::local_path::is_local(path) {
            return Err(format!("That attachment path is not local: {}", name(path)));
        }
    }
    let base = format!("{}-{parked_at}", entries.len());
    let id = (1..)
        .map(|suffix| {
            if suffix == 1 {
                base.clone()
            } else {
                format!("{base}-{suffix}")
            }
        })
        .find(|id| entries.iter().all(|old| old.id != *id))
        .ok_or_else(|| "Could not name this parked message.".to_owned())?;
    let item = ParkedMessage {
        id,
        text: text.to_owned(),
        attachments: attachments.to_vec(),
        quotes: quotes.to_vec(),
        missing_attachments: Vec::new(),
        parked_at,
    };
    entries.push(item.clone());
    entries.sort_by(|a, b| b.parked_at.cmp(&a.parked_at).then_with(|| b.id.cmp(&a.id)));
    write(folder, conversation, &entries)?;
    Ok(for_caller(item))
}

/// Lists drafts newest first. Damaged and newer files are moved aside before returning an error.
pub fn list(folder: &Path, conversation: &str) -> Result<Vec<ParkedMessage>, String> {
    Ok(read(folder, conversation)?
        .into_iter()
        .map(for_caller)
        .collect())
}

/// Reads the newest draft without removing it.
pub fn bring_newest(folder: &Path, conversation: &str) -> Result<Option<ParkedMessage>, String> {
    Ok(read(folder, conversation)?
        .into_iter()
        .next()
        .map(for_caller))
}

/// Reads one named draft without removing it.
pub fn bring_one(folder: &Path, conversation: &str, id: &str) -> Result<ParkedMessage, String> {
    read(folder, conversation)?
        .into_iter()
        .find(|item| item.id == id)
        .map(for_caller)
        .ok_or_else(|| "That parked message is no longer there.".to_owned())
}

/// Removes one named draft after it has been placed in the message box.
pub fn remove(folder: &Path, conversation: &str, id: &str) -> Result<(), String> {
    let mut entries = read(folder, conversation)?;
    let before = entries.len();
    entries.retain(|item| item.id != id);
    if entries.len() == before {
        return Err("That parked message is no longer there.".into());
    }
    write(folder, conversation, &entries)
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn for_caller(mut item: ParkedMessage) -> ParkedMessage {
    let mut available = Vec::new();
    for attachment in item.attachments.drain(..) {
        if attachment.exists() {
            available.push(attachment);
        } else {
            item.missing_attachments.push(name(&attachment));
        }
    }
    item.attachments = available;
    item
}

fn read(folder: &Path, conversation: &str) -> Result<Vec<ParkedMessage>, String> {
    let path = file(folder, conversation)?;
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => {
            return Err(format!(
                "Could not read parked messages from {}.",
                name(&path)
            ))
        }
    };
    let value = match serde_json::from_slice::<Value>(&bytes) {
        Ok(value) => value,
        Err(_) => {
            return aside(&path, "damaged")
                .and(Err("Damaged parked messages were kept aside.".into()))
        }
    };
    let version = value.get("version").and_then(Value::as_u64);
    if version != Some(FILE_VERSION) {
        let reason = if version.is_some_and(|found| found > FILE_VERSION) {
            "newer"
        } else {
            "damaged"
        };
        return aside(&path, reason).and(Err("Parked messages were kept aside.".into()));
    }
    let Some(rows) = value.get("messages").and_then(Value::as_array) else {
        return aside(&path, "damaged").and(Err("Damaged parked messages were kept aside.".into()));
    };
    let Some(mut entries) = rows.iter().map(parse).collect::<Option<Vec<_>>>() else {
        return aside(&path, "damaged").and(Err("Damaged parked messages were kept aside.".into()));
    };
    if entries
        .iter()
        .flat_map(|item| &item.attachments)
        .any(|path| !dawsha_core::local_path::is_local(path))
    {
        return aside(&path, "damaged")
            .and(Err("Invalid attachment paths were kept aside.".into()));
    }
    entries.sort_by(|a, b| b.parked_at.cmp(&a.parked_at).then_with(|| b.id.cmp(&a.id)));
    Ok(entries)
}

fn parse(value: &Value) -> Option<ParkedMessage> {
    let quotes = match value.get("quotes") {
        None => Vec::new(),
        Some(quotes) => quotes
            .as_array()?
            .iter()
            .map(|quote| {
                Some(crate::quotes::QuoteDraft {
                    quote: quote.get("quote")?.as_str()?.to_owned(),
                    comment: quote.get("comment")?.as_str()?.to_owned(),
                })
            })
            .collect::<Option<Vec<_>>>()?,
    };
    Some(ParkedMessage {
        id: value.get("id")?.as_str()?.to_owned(),
        text: value.get("text")?.as_str()?.to_owned(),
        attachments: value
            .get("attachments")?
            .as_array()?
            .iter()
            .map(|path| path.as_str().map(PathBuf::from))
            .collect::<Option<Vec<_>>>()?,
        quotes,
        missing_attachments: Vec::new(),
        parked_at: value.get("parkedAt")?.as_u64()?,
    })
}

fn write(folder: &Path, conversation: &str, entries: &[ParkedMessage]) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|_| "Could not create the parked messages folder.".to_owned())?;
    let messages: Vec<Value> = entries.iter().map(|item| json!({
        "id": item.id,
        "text": item.text,
        "attachments": item.attachments.iter().map(|path| path.to_string_lossy().into_owned()).collect::<Vec<_>>(),
        "quotes": item.quotes.iter().map(|quote| json!({ "quote": quote.quote, "comment": quote.comment })).collect::<Vec<_>>(),
        "parkedAt": item.parked_at,
    })).collect();
    let bytes = serde_json::to_vec(&json!({ "version": FILE_VERSION, "messages": messages }))
        .map_err(|_| "Could not encode parked messages.".to_owned())?;
    let path = file(folder, conversation)?;
    dawsha_store::write_atomic(&path, &bytes)
        .map_err(|_| format!("Could not save {}.", name(&path)))
}

fn aside(path: &Path, reason: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Parked file has no folder.".to_owned())?;
    let stem = name(path);
    for index in 0..1000 {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!("-{index}")
        };
        let target = parent.join(format!("{stem}.{reason}{suffix}.kept-aside"));
        if !target.exists() {
            return std::fs::rename(path, &target)
                .map_err(|_| format!("Could not keep {stem} aside."));
        }
    }
    Err(format!("Could not find a name to keep {stem} aside."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);
    fn folder() -> PathBuf {
        std::env::temp_dir().join(format!(
            "dawsha-parked-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn survives_reopening_the_same_folder() {
        let folder = folder();
        park(&folder, "claude:conversation_7", "draft", &[], 1).expect("park");
        assert_eq!(
            list(&folder, "claude:conversation_7").expect("reopen")[0].text,
            "draft"
        );
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }

    #[test]
    fn parked_quotes_survive_reopening_the_same_folder() {
        let folder = folder();
        let quotes = [crate::quotes::QuoteDraft {
            quote: "answer text".into(),
            comment: "follow up".into(),
        }];
        park_with_quotes(&folder, "claude:conversation_7", "draft", &[], &quotes, 1).expect("park");
        let reopened = list(&folder, "claude:conversation_7").expect("reopen");
        assert_eq!(reopened[0].quotes, quotes);
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }

    #[test]
    fn a_quote_without_typed_text_can_be_parked() {
        let folder = folder();
        let quotes = [crate::quotes::QuoteDraft {
            quote: "answer text".into(),
            comment: "follow up".into(),
        }];
        park_with_quotes(&folder, "conversation_8", "", &[], &quotes, 1).expect("park");
        assert_eq!(
            list(&folder, "conversation_8").expect("list")[0].quotes,
            quotes
        );
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }

    #[test]
    fn missing_attachments_do_not_hide_message_or_present_files() {
        let folder = folder();
        let present = folder.join("here.txt");
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(&present, "file").expect("write file");
        let gone = folder.join("gone.txt");
        park(
            &folder,
            "codex:thread-1",
            "text",
            &[present.clone(), gone],
            2,
        )
        .expect("park");
        let item = bring_newest(&folder, "codex:thread-1")
            .expect("read")
            .expect("item");
        assert_eq!(item.attachments, vec![present]);
        assert_eq!(item.missing_attachments, vec!["gone.txt"]);
        assert_eq!(
            list(&folder, "codex:thread-1").expect("still parked").len(),
            1
        );
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }

    #[test]
    fn later_writes_keep_paths_for_temporarily_missing_files() {
        let folder = folder();
        std::fs::create_dir_all(&folder).expect("folder");
        let attachment = folder.join("drive-file.txt");
        park(
            &folder,
            "codex:drive",
            "first",
            std::slice::from_ref(&attachment),
            1,
        )
        .expect("park first");
        assert_eq!(
            list(&folder, "codex:drive").expect("list")[0].missing_attachments,
            vec!["drive-file.txt"]
        );
        park(&folder, "codex:drive", "second", &[], 2).expect("park second");
        std::fs::write(&attachment, "back").expect("restore attachment");
        let first = bring_one(&folder, "codex:drive", "0-1").expect("first message");
        assert_eq!(first.attachments, vec![attachment]);
        assert!(first.missing_attachments.is_empty());
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }

    #[test]
    fn full_list_refuses_to_drop_a_message() {
        let folder = folder();
        for at in 0..MAX_PARKED as u64 {
            park(&folder, "claude:full", "draft", &[], at).expect("park");
        }
        assert!(park(&folder, "claude:full", "last", &[], 99).is_err());
        assert_eq!(
            list(&folder, "claude:full").expect("list").len(),
            MAX_PARKED
        );
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }

    #[test]
    fn refuses_an_empty_message_without_files() {
        let folder = folder();
        assert!(park(&folder, "codex:empty", " \n ", &[], 1).is_err());
        assert!(!folder.exists());
    }

    #[test]
    fn damaged_file_is_kept_aside() {
        let folder = folder();
        std::fs::create_dir_all(&folder).expect("folder");
        let path = file(&folder, "agy:session-1").expect("valid key");
        std::fs::write(&path, b"not json").expect("write damaged file");
        assert!(list(&folder, "agy:session-1").is_err());
        assert!(!path.exists());
        assert!(std::fs::read_dir(&folder)
            .expect("read folder")
            .any(|entry| entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .contains("kept-aside")));
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }
}
