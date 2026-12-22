//! Agent rules and Claude feature switches in Settings.

use dawsha_status::rules::{validate_rule_overrides, AgentRule};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Maximum agent rules file size, matching Electron.
pub const RULES_MAX_BYTES: usize = 128 * 1024;
const BUILT_IN_RULES: usize = 23;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
type SettingsObject = Map<String, Value>;

/// A Claude feature switch supported by Dawsha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureId {
    /// Claude Code to-do tools.
    TodoTools,
    /// Claude Code task tools.
    Tasks,
}

impl FeatureId {
    /// The stable feature id used by the Settings row.
    pub const fn id(self) -> &'static str {
        match self {
            Self::TodoTools => "todo-tools",
            Self::Tasks => "tasks",
        }
    }

    /// The Claude environment variable for this feature.
    pub const fn env(self) -> &'static str {
        match self {
            Self::TodoTools => "CLAUDE_CODE_ENABLE_TODO_TOOLS",
            Self::Tasks => "CLAUDE_CODE_ENABLE_TASKS",
        }
    }

    /// The Settings label for this feature.
    pub const fn label(self) -> &'static str {
        match self {
            Self::TodoTools => "To-do tools",
            Self::Tasks => "Task tools",
        }
    }

    /// The Settings description for this feature.
    pub const fn description(self) -> &'static str {
        match self {
            Self::TodoTools => "Lets Claude keep a to-do list while it works. The In this chat to-do card shows it.",
            Self::Tasks => "Lets Claude create and update tasks. Needed with the to-do tools for a full list.",
        }
    }
}

/// The state of one feature switch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureState {
    /// The switch id.
    pub id: FeatureId,
    /// Whether the environment variable enables it.
    pub on: bool,
}

/// User rules file status and validation errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesInfo {
    /// The file's path.
    pub path: PathBuf,
    /// Number of shipped activity rules, matching Electron's rules engine.
    pub built_in: usize,
    /// Whether the file exists.
    pub exists: bool,
    /// Number of valid user rules loaded.
    pub loaded: usize,
    /// Validation or read errors.
    pub errors: Vec<String>,
}

/// The result of loading rules and feature switches for Settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    /// User rules file status.
    pub rules_info: RulesInfo,
    /// Valid override rules from the file.
    pub rules: Vec<AgentRule>,
    /// Feature switches from Claude settings.
    pub features: Vec<FeatureState>,
    /// Claude settings file path, when known.
    pub features_file: Option<PathBuf>,
    /// Claude settings file error, when unreadable or malformed.
    pub features_error: Option<String>,
}

/// Settings state used by the main window.
#[derive(Debug, Default)]
pub struct State {
    /// Dawsha's user data folder.
    pub user_data: Option<PathBuf>,
    /// Claude Code settings folder.
    pub claude_config: Option<PathBuf>,
    /// Agent rules file status.
    pub rules_info: Option<RulesInfo>,
    /// Last good rule overrides used by activity detection.
    pub rules: Vec<AgentRule>,
    /// Claude Code feature switch statuses.
    pub features: Vec<FeatureState>,
    /// Claude settings file shown in the card.
    pub features_file: Option<PathBuf>,
    /// Feature switch read or write error.
    pub features_error: Option<String>,
    /// Feature being updated, while its file write is in flight.
    pub busy: Option<FeatureId>,
    /// Whether rules are being reloaded.
    pub rules_busy: bool,
    /// Whether startup or Settings is reading the rules and feature switches.
    pub loading: bool,
}

/// Reads rule status and feature switches from the two supplied folders.
pub fn load(user_data: &Path, claude_config: Option<&Path>, previous: &[AgentRule]) -> Loaded {
    let reloaded = reload_rules(user_data, previous);
    match claude_config {
        Some(config) => match read_features(config) {
            Ok(features) => Loaded {
                rules_info: reloaded.info,
                rules: reloaded.rules,
                features,
                features_file: Some(config.join("settings.json")),
                features_error: None,
            },
            Err(error) => Loaded {
                rules_info: reloaded.info,
                rules: reloaded.rules,
                features: feature_defaults(),
                features_file: Some(config.join("settings.json")),
                features_error: Some(error),
            },
        },
        None => Loaded {
            rules_info: reloaded.info,
            rules: reloaded.rules,
            features: feature_defaults(),
            features_file: None,
            features_error: Some("Claude Code settings folder could not be found.".into()),
        },
    }
}

/// Inspects the rule file without creating it.
pub fn inspect_rules(user_data: &Path) -> RulesInfo {
    let path = user_data.join("agent-rules.json");
    match read_rules(&path) {
        Ok(Some(rules)) => RulesInfo {
            path,
            built_in: BUILT_IN_RULES,
            exists: true,
            loaded: rules.len(),
            errors: Vec::new(),
        },
        Ok(None) => RulesInfo {
            path,
            built_in: BUILT_IN_RULES,
            exists: false,
            loaded: 0,
            errors: Vec::new(),
        },
        Err(error) => RulesInfo {
            path,
            built_in: BUILT_IN_RULES,
            exists: true,
            loaded: 0,
            errors: vec![error],
        },
    }
}

/// Reloads user rules, retaining the last valid rules when the file is malformed.
pub fn reload_rules(user_data: &Path, previous: &[AgentRule]) -> RulesReload {
    let info = inspect_rules(user_data);
    let rules = match read_rules(&info.path) {
        Ok(Some(rules)) => rules,
        Ok(None) if info.errors.is_empty() => Vec::new(),
        Ok(None) | Err(_) => previous.to_vec(),
    };
    RulesReload { info, rules }
}

/// The info and active rules after a reload.
#[derive(Clone, Debug, PartialEq)]
pub struct RulesReload {
    /// Current file status.
    pub info: RulesInfo,
    /// Rules to keep active, including last good rules on a failed reload.
    pub rules: Vec<AgentRule>,
}

/// Ensures the commented starter file exists and returns its confined path.
pub fn ensure_rules_file(user_data: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(user_data)
        .map_err(|_| "The agent rules folder could not be created.".to_string())?;
    let root = fs::canonicalize(user_data)
        .map_err(|_| "The agent rules folder could not be opened.".to_string())?;
    let path = root.join("agent-rules.json");
    if let Err(error) = fs::symlink_metadata(&path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            return Err("The agent rules file could not be opened.".into());
        }
        let template = concat!(
            "// Dawsha agent rules. Fix a wrong state here, then press Reload in Settings > Agent status.\n",
            "// state: blocked, working or idle. priority: higher wins.\n",
            "// region: title, recent, afterLastRule or bottomLines(12).\n",
            "// matchers: every matcher must match; use contains, regex, all, any or not.\n",
            "// Example: { \"rules\": [ { \"agent\": \"claude\", \"id\": \"my-rule\", \"state\": \"blocked\", \"priority\": 2000, \"region\": \"recent\", \"matchers\": [ { \"contains\": \"Approve this plan\" } ] } ] }\n",
            "{ \"rules\": [] }\n"
        );
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => std::io::Write::write_all(&mut file, template.as_bytes())
                .map_err(|_| "The agent rules file could not be created.".to_string())?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("The agent rules file could not be created.".into()),
        }
    }
    let target = fs::canonicalize(&path)
        .map_err(|_| "The agent rules file could not be opened.".to_string())?;
    if !target.starts_with(&root) {
        return Err("The agent rules file points outside Dawsha's data folder.".into());
    }
    Ok(target)
}

/// Reads the two Claude feature switches without changing settings.json.
pub fn read_features(config: &Path) -> Result<Vec<FeatureState>, String> {
    let root = existing_or_created_root(config, false)?;
    let path = root.join("settings.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(feature_defaults()),
        Err(_) => return Err("Claude Code settings.json could not be read.".into()),
    };
    let (_, env) = parse_claude_settings(&text)?;
    Ok(feature_states(&env))
}

/// Merges one feature variable into Claude settings and atomically saves the file.
pub fn set_feature(config: &Path, id: FeatureId, on: bool) -> Result<Vec<FeatureState>, String> {
    let root = existing_or_created_root(config, true)?;
    let path = root.join("settings.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err("Claude Code settings.json could not be read.".into()),
    };
    let (mut object, mut env) = parse_claude_settings(&text)?;
    if on {
        env.insert(id.env().into(), Value::String("1".into()));
    } else {
        env.remove(id.env());
    }
    if on || object.contains_key("env") {
        object.insert("env".into(), Value::Object(env.clone()));
    }
    let saved = format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(object))
            .map_err(|_| "Claude Code settings.json could not be saved.".to_string())?
    );
    atomic_write(&root, &path, &saved)?;
    Ok(feature_states(&env))
}

/// Returns the Claude settings folder, honoring Electron's environment overrides.
pub fn claude_config_from(
    user_profile: Option<&Path>,
    home: Option<&Path>,
    config_dir: Option<&Path>,
    dawsha_claude_home: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(path) = dawsha_claude_home {
        return Some(path.join(".claude"));
    }
    config_dir
        .map(Path::to_path_buf)
        .or_else(|| user_profile.or(home).map(|path| path.join(".claude")))
}

fn read_rules(path: &Path) -> Result<Option<Vec<AgentRule>>, String> {
    let root = path
        .parent()
        .ok_or_else(|| "The agent rules path is invalid.".to_string())?;
    if !root.exists() {
        return Ok(None);
    }
    let root = fs::canonicalize(root)
        .map_err(|_| "The agent rules folder could not be opened.".to_string())?;
    let candidate = root.join("agent-rules.json");
    let target = match fs::symlink_metadata(&candidate) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("The agent rules file could not be read.".into()),
        Ok(_) => fs::canonicalize(&candidate)
            .map_err(|_| "The agent rules file could not be opened.".to_string())?,
    };
    if !target.starts_with(&root) {
        return Err("The agent rules file points outside Dawsha's data folder.".into());
    }
    let text = fs::read_to_string(&target)
        .map_err(|_| "The agent rules file could not be read.".to_string())?;
    if text.len() > RULES_MAX_BYTES {
        return Err("Agent rules file exceeds 128 KB.".into());
    }
    let json = strip_line_comments(&text);
    let value = serde_json::from_str::<Value>(&json)
        .map_err(|_| "Agent rules file is not valid JSON.".to_string())?;
    validate_rule_overrides(&value)
        .map(Some)
        .map_err(|error| format!("Agent rules file: {error}"))
}

fn strip_line_comments(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_claude_settings(text: &str) -> Result<(SettingsObject, SettingsObject), String> {
    if text.trim().is_empty() {
        return Ok((Map::new(), Map::new()));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value = serde_json::from_str::<Value>(text).map_err(|_| {
        "Claude Code settings.json is not valid JSON, so Dawsha did not change it. Fix the file, then try again.".to_string()
    })?;
    let object = value.as_object().cloned().ok_or_else(|| {
        "Claude Code settings.json is not a JSON object, so Dawsha did not change it.".to_string()
    })?;
    let env = match object.get("env") {
        Some(Value::Object(env)) => env.clone(),
        Some(_) => return Err("The \"env\" entry in Claude Code settings.json is not an object, so Dawsha did not change it.".into()),
        None => Map::new(),
    };
    Ok((object, env))
}

fn feature_states(env: &Map<String, Value>) -> Vec<FeatureState> {
    [FeatureId::TodoTools, FeatureId::Tasks]
        .into_iter()
        .map(|id| {
            let on = env.get(id.env()).is_some_and(|value| {
                value == "1"
                    || value == 1
                    || value == true
                    || value
                        .as_str()
                        .is_some_and(|text| text.eq_ignore_ascii_case("true"))
            });
            FeatureState { id, on }
        })
        .collect()
}

fn feature_defaults() -> Vec<FeatureState> {
    [FeatureId::TodoTools, FeatureId::Tasks]
        .into_iter()
        .map(|id| FeatureState { id, on: false })
        .collect()
}

fn existing_or_created_root(config: &Path, create: bool) -> Result<PathBuf, String> {
    if create {
        fs::create_dir_all(config)
            .map_err(|_| "Claude settings folder could not be opened.".to_string())?;
    }
    if !config.exists() {
        return Ok(config.to_path_buf());
    }
    let root = fs::canonicalize(config)
        .map_err(|_| "Claude settings folder could not be opened.".to_string())?;
    if !root.is_dir() {
        return Err("Claude settings folder is not a folder.".into());
    }
    Ok(root)
}

fn atomic_write(root: &Path, path: &Path, text: &str) -> Result<(), String> {
    if path.exists() {
        let target = fs::canonicalize(path)
            .map_err(|_| "Claude Code settings.json could not be read.".to_string())?;
        if !target.starts_with(root) {
            return Err("Claude Code settings.json points outside its config folder.".into());
        }
    }
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = root.join(format!(".settings-{}-{sequence}.tmp", std::process::id()));
    fs::write(&temp, text).map_err(|_| {
        "Claude Code settings.json could not be saved. Nothing was changed.".to_string()
    })?;
    if fs::rename(&temp, path).is_err() {
        let _ = fs::remove_file(&temp);
        return Err("Claude Code settings.json could not be saved. Nothing was changed.".into());
    }
    Ok(())
}

/// Opens an existing or newly created rules file in the default editor.
pub fn open_rules(user_data: &Path) -> Result<(), String> {
    let path = ensure_rules_file(user_data)?;
    #[cfg(windows)]
    let result = Command::new("explorer")
        .arg(crate::path_utils::plain_path(&path))
        .spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open").arg(path).spawn();
    result
        .map(|_| ())
        .map_err(|_| "The agent rules file could not be opened.".into())
}
