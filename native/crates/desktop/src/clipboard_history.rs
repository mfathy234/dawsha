//! The clipboard history: the text copied inside Dawsha, kept in the native data folder so the
//! Clipboard panel can copy, paste or delete an entry again. The limits and the secret rules are
//! Dawsha 1's, and so is the same-text-moves-to-the-top rule.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

/// Encrypted for the current Windows user (DPAPI), as copied text can hold tokens and passwords.
pub const FILE_NAME: &str = "clipboard-history.dpapi";
pub const MAX_CLIPS: usize = 100;
pub const MAX_CLIP_CHARS: usize = 100_000;
pub const MAX_TOTAL_CHARS: usize = 1_000_000;
pub const PREVIEW_CHARS: usize = 600;
pub const MAX_PAGE: usize = 100;
const MAX_TOKENS_CHECKED: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    pub id: String,
    pub text: String,
    pub at: i64,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Url,
    Json,
    Sql,
    Command,
    Path,
    Text,
}

impl ClipKind {
    pub fn label(self) -> &'static str {
        match self {
            ClipKind::Url => "URL",
            ClipKind::Json => "JSON",
            ClipKind::Sql => "SQL",
            ClipKind::Command => "Command",
            ClipKind::Path => "Path",
            ClipKind::Text => "Text",
        }
    }
}

/// Where a copy goes: the system clipboard in the app, a recorder in tests.
pub trait ClipboardSink {
    fn write_text(&mut self, text: &str);
}

/// One row of the panel: the preview, not the whole text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipItem {
    pub id: String,
    pub preview: String,
    pub truncated: bool,
    pub length: usize,
    pub kind: ClipKind,
    pub at: i64,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClipPage {
    pub items: Vec<ClipItem>,
    pub total: usize,
    pub pinned: usize,
    pub all: usize,
}

const SECRET_TOKENS: &[&str] = &[
    r"^eyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]*$",
    r"^(sk|pk|rk)[-_](live|test|proj|ant)?[-_]?[A-Za-z0-9_-]{16,}$",
    r"^(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}$",
    r"^github_pat_[A-Za-z0-9_]{20,}$",
    r"^xox[abprs]-[A-Za-z0-9-]{10,}$",
    r"^(AKIA|ASIA)[0-9A-Z]{16}$",
    r"^AIza[0-9A-Za-z_-]{30,}$",
    r"^npm_[A-Za-z0-9]{30,}$",
    r"^[A-Fa-f0-9]{40,}$",
];

const SECRET_TEXT: &[&str] = &[
    r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{16,}",
    r#"(?i)(?:password|passwd|pwd|secret|client[_-]?secret|token|api[_-]?key|access[_-]?key|private[_-]?key|authorization)["']?\s*[:=]\s*["']?[^\s"',;]{4,}"#,
    r"(?i)\b[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@",
    r"(?i)\b(?:password|pwd|accountkey|sharedaccesskey)\s*=\s*[^;\s]+",
];

static SECRET_TOKEN_RES: LazyLock<Vec<Regex>> = LazyLock::new(|| compile(SECRET_TOKENS));
static SECRET_TEXT_RES: LazyLock<Vec<Regex>> = LazyLock::new(|| compile(SECRET_TEXT));
static BASE64ISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9+/_-]{32,}={0,2}$").expect("pattern"));
static SQL_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(select|insert|update|delete|with|create|alter|drop|truncate|explain)\b")
        .expect("pattern")
});
static SQL_WORDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(from|into|set|table|values|where)\b").expect("pattern"));
static COMMAND_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:\$\s*)?(npm|npx|pnpm|yarn|git|dotnet|docker|kubectl|node|python3?|pip|cargo|go|make|curl|cd|ls|dir|cat|echo|az|gh|claude|codex|winget|brew|apt|sudo)\b").expect("pattern")
});
static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^https?://\S+$").expect("pattern"));
static PATH_DRIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z]:[\\/]").expect("pattern"));
static PATH_RELATIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\.{0,2}/|~/)[A-Za-z0-9_./@ -]+$").expect("pattern"));

fn compile(patterns: &[&str]) -> Vec<Regex> {
    patterns
        .iter()
        .map(|p| Regex::new(p).expect("secret pattern"))
        .collect()
}

/// Long runs of mixed letters and digits are keys more often than words; paths and plain words are not.
fn mixed_run(token: &str) -> bool {
    BASE64ISH.is_match(token)
        && token.chars().any(|c| c.is_ascii_lowercase())
        && token.chars().any(|c| c.is_ascii_uppercase())
        && token.chars().any(|c| c.is_ascii_digit())
}

/// True when the text looks like a token, key, password or private key, so it is never kept.
pub fn looks_secret(text: &str) -> bool {
    if SECRET_TEXT_RES.iter().any(|re| re.is_match(text)) {
        return true;
    }
    text.split_whitespace()
        .take(MAX_TOKENS_CHECKED)
        .any(|token| SECRET_TOKEN_RES.iter().any(|re| re.is_match(token)) || mixed_run(token))
}

pub fn clip_kind(text: &str) -> ClipKind {
    let value = text.trim();
    if URL.is_match(value) {
        return ClipKind::Url;
    }
    let bracketed = (value.starts_with('[') && value.ends_with(']'))
        || (value.starts_with('{') && value.ends_with('}'));
    if bracketed && serde_json::from_str::<Value>(value).is_ok() {
        return ClipKind::Json;
    }
    if SQL_START.is_match(value) && SQL_WORDS.is_match(value) {
        return ClipKind::Sql;
    }
    let one_line = !value.contains('\n');
    if one_line && COMMAND_START.is_match(value) {
        return ClipKind::Command;
    }
    if one_line && (PATH_DRIVE.is_match(value) || PATH_RELATIVE.is_match(value)) {
        return ClipKind::Path;
    }
    ClipKind::Text
}

pub fn clip_total(list: &[ClipEntry]) -> usize {
    list.iter().map(|clip| clip.text.chars().count()).sum()
}

/// Keeps at most [`MAX_CLIPS`] and [`MAX_TOTAL_CHARS`]. The oldest unpinned go first, then the oldest pinned.
pub fn trim_clips(list: &[ClipEntry]) -> Vec<ClipEntry> {
    let mut ordered: Vec<ClipEntry> = list.to_vec();
    ordered.sort_by_key(|clip| std::cmp::Reverse(clip.at));
    let mut keep = vec![true; ordered.len()];
    let mut count = ordered.len();
    let mut total = clip_total(&ordered);
    for pinned in [false, true] {
        for i in (0..ordered.len()).rev() {
            if count <= MAX_CLIPS && total <= MAX_TOTAL_CHARS {
                break;
            }
            if ordered[i].pinned != pinned || !keep[i] {
                continue;
            }
            keep[i] = false;
            count -= 1;
            total -= ordered[i].text.chars().count();
        }
    }
    ordered
        .into_iter()
        .zip(keep)
        .filter_map(|(clip, kept)| kept.then_some(clip))
        .collect()
}

/// The list with `text` copied at `now`. The same text again moves to the top and keeps its id and pin.
/// Empty, huge and secret-looking text is skipped: the same list comes back.
pub fn add_clip(list: &[ClipEntry], text: &str, now: i64, id: &str) -> Vec<ClipEntry> {
    if text.trim().is_empty() || text.chars().count() > MAX_CLIP_CHARS || looks_secret(text) {
        return list.to_vec();
    }
    let next = match list.iter().find(|clip| clip.text == text) {
        Some(same) => {
            let mut moved = vec![ClipEntry {
                at: now,
                ..same.clone()
            }];
            moved.extend(list.iter().filter(|clip| clip.id != same.id).cloned());
            moved
        }
        None => {
            let mut fresh = vec![ClipEntry {
                id: id.to_string(),
                text: text.to_string(),
                at: now,
                pinned: false,
            }];
            fresh.extend(list.iter().cloned());
            fresh
        }
    };
    trim_clips(&next)
}

/// The list with the pin of clip `id` flipped. Order and text stay as they are, as in Dawsha 1.
pub fn toggle_pin(list: &[ClipEntry], id: &str) -> Vec<ClipEntry> {
    list.iter()
        .map(|clip| {
            if clip.id == id {
                ClipEntry {
                    pinned: !clip.pinned,
                    ..clip.clone()
                }
            } else {
                clip.clone()
            }
        })
        .collect()
}

/// Clips whose text holds every word of the query (case ignored), optionally only the pinned ones.
pub fn search_clips<'a>(
    list: &'a [ClipEntry],
    query: &str,
    pinned_only: bool,
) -> Vec<&'a ClipEntry> {
    let lowered = query.to_lowercase();
    let words: Vec<&str> = lowered.split_whitespace().collect();
    list.iter()
        .filter(|clip| !pinned_only || clip.pinned)
        .filter(|clip| {
            let text = clip.text.to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .collect()
}

/// The first line of a clip, cut to `max` characters, for names in confirmations.
pub fn clip_name(text: &str, max: usize) -> String {
    let line = text.trim().split('\n').next().unwrap_or("").trim();
    if line.chars().count() > max {
        let head: String = line.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        line.to_string()
    }
}

pub fn clip_preview(text: &str) -> (String, bool) {
    if text.chars().count() > PREVIEW_CHARS {
        (
            text.chars().take(PREVIEW_CHARS).collect::<String>() + "…",
            true,
        )
    } else {
        (text.to_string(), false)
    }
}

/// Reads saved clips, dropping anything malformed, duplicated or secret-looking.
pub fn sanitize_clips(value: &Value) -> Vec<ClipEntry> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let (Some(id), Some(text), Some(at)) = (
            item.get("id").and_then(Value::as_str),
            item.get("text").and_then(Value::as_str),
            item.get("at").and_then(Value::as_i64),
        ) else {
            continue;
        };
        if id.is_empty()
            || !seen.insert(id.to_string())
            || text.is_empty()
            || text.chars().count() > MAX_CLIP_CHARS
            || looks_secret(text)
        {
            continue;
        }
        let pinned = item.get("pinned").and_then(Value::as_bool).unwrap_or(false);
        out.push(ClipEntry {
            id: id.to_string(),
            text: text.to_string(),
            at,
            pinned,
        });
    }
    trim_clips(&out)
}

/// The clipboard history of one data folder. Reads the file once when opened and writes it after each change.
#[derive(Debug)]
pub struct ClipboardHistory {
    path: PathBuf,
    list: Vec<ClipEntry>,
    seq: u64,
}

impl ClipboardHistory {
    /// Opens the history kept in `folder`; a missing or unreadable file is an empty history.
    pub fn open(folder: &Path) -> Self {
        let path = folder.join(FILE_NAME);
        let list = fs::read(&path)
            .ok()
            .and_then(|bytes| dawsha_winsafe::unprotect(&bytes).ok())
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .map_or_else(Vec::new, |value| sanitize_clips(&value));
        Self { path, list, seq: 0 }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn entries(&self) -> &[ClipEntry] {
        &self.list
    }

    fn fresh_id(&mut self, now: i64) -> String {
        loop {
            self.seq += 1;
            let id = format!("clip-{now}-{}", self.seq);
            if !self.list.iter().any(|clip| clip.id == id) {
                return id;
            }
        }
    }

    fn replace(&mut self, next: Vec<ClipEntry>) -> Result<(), String> {
        if next == self.list {
            return Ok(());
        }
        self.list = next;
        self.save()
    }

    /// Records text copied inside Dawsha. Nothing is stored when `enabled` is false.
    pub fn record(&mut self, enabled: bool, text: &str, now: i64) -> Result<(), String> {
        if !enabled {
            return Ok(());
        }
        let id = self.fresh_id(now);
        let next = add_clip(&self.list, text, now, &id);
        self.replace(next)
    }

    /// One page of the panel: matching clips, newest first, previews only.
    pub fn page(&self, query: &str, pinned_only: bool, offset: usize, limit: usize) -> ClipPage {
        let matching = search_clips(&self.list, query, pinned_only);
        let limit = limit.clamp(1, MAX_PAGE);
        let items = matching
            .iter()
            .skip(offset)
            .take(limit)
            .map(|clip| {
                let (preview, truncated) = clip_preview(&clip.text);
                ClipItem {
                    id: clip.id.clone(),
                    preview,
                    truncated,
                    length: clip.text.chars().count(),
                    kind: clip_kind(&clip.text),
                    at: clip.at,
                    pinned: clip.pinned,
                }
            })
            .collect();
        ClipPage {
            items,
            total: matching.len(),
            pinned: self.list.iter().filter(|clip| clip.pinned).count(),
            all: self.list.len(),
        }
    }

    pub fn text(&self, id: &str) -> Option<&str> {
        self.list
            .iter()
            .find(|clip| clip.id == id)
            .map(|clip| clip.text.as_str())
    }

    /// Copies a clip again: the text goes to `sink` and the clip moves to the top. False when the clip is gone.
    pub fn copy(
        &mut self,
        id: &str,
        now: i64,
        sink: &mut impl ClipboardSink,
    ) -> Result<bool, String> {
        let Some(text) = self.text(id).map(str::to_string) else {
            return Ok(false);
        };
        sink.write_text(&text);
        let next = add_clip(&self.list, &text, now, id);
        self.replace(next)?;
        Ok(true)
    }

    /// Pins or unpins one clip. Its place in the list does not change.
    pub fn toggle_pin(&mut self, id: &str) -> Result<(), String> {
        let next = toggle_pin(&self.list, id);
        self.replace(next)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let next: Vec<ClipEntry> = self
            .list
            .iter()
            .filter(|clip| clip.id != id)
            .cloned()
            .collect();
        self.replace(next)
    }

    /// Removes every clip that is not pinned and returns how many went.
    pub fn clear_unpinned(&mut self) -> Result<usize, String> {
        let before = self.list.len();
        let next: Vec<ClipEntry> = self
            .list
            .iter()
            .filter(|clip| clip.pinned)
            .cloned()
            .collect();
        self.replace(next)?;
        Ok(before - self.list.len())
    }

    /// Writes the list through a temporary file, so a crash cannot leave half of it.
    pub fn save(&self) -> Result<(), String> {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder)
            .map_err(|_| "Clipboard history folder could not be created.".to_string())?;
        let items: Vec<Value> = self
            .list
            .iter()
            .map(|clip| json!({ "id": clip.id, "text": clip.text, "at": clip.at, "pinned": clip.pinned }))
            .collect();
        let bytes = serde_json::to_vec(&Value::Array(items))
            .map_err(|_| "Clipboard history could not be encoded.".to_string())?;
        // Never written in the clear: if encryption is unavailable, the history stays in memory only.
        let bytes = dawsha_winsafe::protect(&bytes).map_err(|_| {
            "Clipboard history could not be encrypted, so it was not saved.".to_string()
        })?;
        let temp = self.path.with_extension("dpapi.tmp");
        #[cfg(unix)]
        let written = {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&temp)
                .and_then(|mut file| {
                    file.set_permissions(fs::Permissions::from_mode(0o600))?;
                    file.write_all(&bytes)
                })
        };
        #[cfg(not(unix))]
        let written = fs::write(&temp, bytes);
        written
            .and_then(|()| fs::rename(&temp, &self.path))
            .map_err(|_| {
                let _ = fs::remove_file(&temp);
                "Clipboard history could not be saved.".to_string()
            })
    }
}
