//! The committed run configurations of a checkout in `.dawsha/run.json` (configFile.ts).

use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dawsha_services::run_jsonc::parse_run_json;
use dawsha_services::run_paths::run_path;
use serde_json::{json, Map, Value};

use crate::model::CustomConfigInput;
use crate::{fail, DebugResult};

/// Where the committed configurations live, relative to the checkout.
pub const RUN_FILE: &str = ".dawsha/run.json";
const MAX_BYTES: u64 = 256 * 1024;
const MAX_ENTRIES: usize = 100;

/// One saved configuration. `id` is set when it overrides a detected one, or once saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: String,
    pub cwd: String,
    pub env: Vec<(String, String)>,
    pub url: Option<String>,
}

fn text_ok(value: &str, max: usize) -> bool {
    value.len() <= max && !value.contains('\0')
}

/// A drive letter or a leading slash: the value would leave the checkout.
fn absolute_like(cwd: &str) -> bool {
    let bytes = cwd.as_bytes();
    matches!(bytes.first(), Some(b'/') | Some(b'\\'))
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn env_key_ok(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// One entry of the file, or None when it is not valid. A working folder must stay inside the checkout.
fn clean(value: &Value) -> Option<StoredConfig> {
    let object = value.as_object()?;
    let string = |key: &str| object.get(key).and_then(Value::as_str);
    let id = string("id").filter(|id| !id.is_empty() && text_ok(id, 512))?;
    let name = string("name").filter(|name| !name.is_empty() && text_ok(name, 200))?;
    let command = string("command").filter(|command| text_ok(command, 8192))?;
    let args = string("args").filter(|args| text_ok(args, 8192))?;
    let cwd = string("cwd").filter(|cwd| !cwd.is_empty()).unwrap_or(".");
    if !text_ok(cwd, 2048)
        || absolute_like(cwd)
        || cwd
            .split(['\\', '/'])
            .any(|part| part == ".." || part.eq_ignore_ascii_case(".git"))
    {
        return None;
    }
    let mut env = Vec::new();
    if let Some(map) = object.get("env").and_then(Value::as_object) {
        for (key, entry) in map.iter().take(100) {
            if let Some(entry) = entry.as_str() {
                if env_key_ok(key) && text_ok(entry, 4096) {
                    env.push((key.clone(), entry.to_string()));
                }
            }
        }
    }
    let url = string("url")
        .filter(|url| text_ok(url, 2048) && http_url(url))
        .map(str::to_string);
    Some(StoredConfig {
        id: id.to_string(),
        name: name.to_string(),
        command: command.to_string(),
        args: args.to_string(),
        cwd: cwd.to_string(),
        env,
        url,
    })
}

/// The entries of a run.json text; damaged entries are skipped.
pub fn parse_stored(source: &str) -> Vec<StoredConfig> {
    let Ok(json) = parse_run_json(source) else {
        return Vec::new();
    };
    let Some(list) = json.get("configurations").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter().take(MAX_ENTRIES).filter_map(clean).collect()
}

/// The saved configurations of a checkout. A missing file is empty; an unreadable or oversized one adds a warning.
pub fn read_stored(folder: &str) -> (Vec<StoredConfig>, Option<String>) {
    let Ok(file) = run_path(Path::new(folder), RUN_FILE, false) else {
        return (Vec::new(), None);
    };
    let size = match fs::metadata(&file) {
        Ok(meta) => meta.len(),
        Err(_) => return (Vec::new(), None),
    };
    if size > MAX_BYTES {
        return (
            Vec::new(),
            Some(".dawsha/run.json is too large and was ignored.".to_string()),
        );
    }
    let mut text = String::new();
    match fs::File::open(&file).and_then(|mut handle| handle.read_to_string(&mut text)) {
        Ok(_) => (parse_stored(&text), None),
        Err(_) => (
            Vec::new(),
            Some(".dawsha/run.json could not be read.".to_string()),
        ),
    }
}

/// The saved configurations as the start of a change. The whole file is written back, so an entry that could not be
/// read would be lost: the change is refused unless every entry was read. A missing or empty file has none to lose.
pub fn read_for_change(folder: &str) -> DebugResult<Vec<StoredConfig>> {
    let unreadable =
        "Dawsha cannot read .dawsha/run.json, so nothing was changed. Fix the file and try again.";
    let root = Path::new(folder);
    let Ok(file) = run_path(root, RUN_FILE, false) else {
        return match fs::symlink_metadata(root.join(RUN_FILE)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            _ => fail(unreadable),
        };
    };
    let mut bytes = Vec::new();
    match fs::File::open(&file) {
        Ok(handle) => handle.take(MAX_BYTES + 1).read_to_end(&mut bytes)?,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return fail(unreadable),
    };
    if bytes.len() as u64 > MAX_BYTES {
        return fail(".dawsha/run.json is too large, so nothing was changed.");
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return fail(unreadable);
    };
    if text.trim_start_matches('\u{feff}').trim().is_empty() {
        return Ok(Vec::new());
    }
    let Ok(Value::Object(json)) = parse_run_json(&text) else {
        return fail(unreadable);
    };
    let total = match json.get("configurations") {
        None => 0,
        Some(Value::Array(list)) => list.len(),
        Some(_) => return fail(unreadable),
    };
    let items = parse_stored(&text);
    if items.len() < total {
        return fail("Some entries in .dawsha/run.json are not valid and would be lost, so nothing was changed. Fix the file and try again.");
    }
    Ok(items)
}

fn entry_json(item: &StoredConfig) -> Value {
    let env: Map<String, Value> = item
        .env
        .iter()
        .map(|(key, value)| (key.clone(), json!(value)))
        .collect();
    let mut object = Map::new();
    object.insert("id".to_string(), json!(item.id));
    object.insert("name".to_string(), json!(item.name));
    object.insert("command".to_string(), json!(item.command));
    object.insert("args".to_string(), json!(item.args));
    object.insert("cwd".to_string(), json!(item.cwd));
    object.insert("env".to_string(), Value::Object(env));
    if let Some(url) = &item.url {
        object.insert("url".to_string(), json!(url));
    }
    Value::Object(object)
}

/// Writes the configurations of a checkout to `.dawsha/run.json` through a temp file.
pub fn write_stored(folder: &str, items: &[StoredConfig]) -> DebugResult<()> {
    if items.len() > MAX_ENTRIES {
        return fail(".dawsha/run.json already holds 100 configurations. Remove one first.");
    }
    let root = Path::new(folder);
    let dir = root.join(".dawsha");
    fs::create_dir_all(&dir)?;
    run_path(root, ".dawsha", true)?;
    let target = dir.join("run.json");
    let temp = dir.join(format!(".run.{}.tmp", unique()));
    let entries: Vec<Value> = items.iter().map(entry_json).collect();
    let body = format!("{}\n", json!({ "configurations": entries }));
    let written = fs::write(&temp, body).and_then(|()| fs::rename(&temp, &target));
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(())
}

/// Turns what the user typed into a stored entry, or says what is wrong.
pub fn from_input(input: &CustomConfigInput, id: &str) -> DebugResult<StoredConfig> {
    let cwd = input.cwd.trim();
    let url = input
        .url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string);
    let env: Map<String, Value> = input
        .env
        .iter()
        .map(|(key, value)| (key.clone(), json!(value)))
        .collect();
    let candidate = clean(&json!({
        "id": id,
        "name": input.name.trim(),
        "command": input.command.trim(),
        "args": input.args.trim(),
        "cwd": if cwd.is_empty() { "." } else { cwd },
        "env": env,
        "url": url.clone().unwrap_or_default(),
    }));
    let Some(value) = candidate else {
        return fail("Name, command, working folder or environment is invalid.");
    };
    if value.name.is_empty() {
        return fail("Give the configuration a name.");
    }
    Ok(value)
}

fn unique() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| u64::try_from(time.as_nanos()).unwrap_or(0))
        .unwrap_or(0);
    format!(
        "{:08x}",
        nanos.wrapping_add(COUNTER.fetch_add(1, Ordering::SeqCst)) & 0xffff_ffff
    )
}

/// A new id for a saved configuration: `custom#<slug>-<random>`.
pub fn custom_id(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(40).collect();
    let slug = if slug.is_empty() {
        "config".to_string()
    } else {
        slug
    };
    format!("custom#{slug}-{}", &unique()[..6])
}
