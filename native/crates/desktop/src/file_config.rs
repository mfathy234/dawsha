//! Project config discovery, parsing, masking, and on-demand value reveal for Files.

use std::path::Path;

const MAX_CONFIG_FILES: usize = 80;
const MAX_CONFIG_BYTES: u64 = 512 * 1024;
const MAX_CONFIG_ENTRIES: usize = 5000;
const MAX_CONFIG_DIRS: usize = 600;
const MAX_CONFIG_DEPTH: usize = 4;

struct ConfigPath {
    relative: String,
    kind: ConfigKind,
    environment: Option<String>,
    local: bool,
}

/// The project config format represented by a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigKind {
    /// appsettings or local.settings JSON.
    AppSettings,
    /// .NET launch profiles.
    Launch,
    /// dotenv file.
    Env,
}

/// A setting found in a project config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigEntry {
    /// Flattened setting name.
    pub key: String,
    /// Public value, or None while a secret is masked.
    pub value: Option<String>,
    /// Whether the value must be revealed on demand.
    pub masked: bool,
    /// One-based line of the setting.
    pub line: usize,
    /// Launch profile name, when this comes from launchSettings.json.
    pub profile: Option<String>,
}

/// A discovered appsettings, launchSettings, or dotenv file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFile {
    /// Project relative path.
    pub path: String,
    /// Source file kind.
    pub kind: ConfigKind,
    /// Environment named by this file, if any.
    pub environment: Option<String>,
    /// Whether this local file overrides the matching non-local file.
    pub local: bool,
    /// Settings found in this file.
    pub entries: Vec<ConfigEntry>,
    /// Why the file could not be parsed or read.
    pub error: Option<String>,
}

/// One config value and its source, ordered by precedence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigSource {
    /// Project-relative source path.
    pub path: String,
    /// One-based source line.
    pub line: usize,
    /// Environment for this source.
    pub environment: Option<String>,
    /// Value, or None while masked.
    pub value: Option<String>,
    /// Whether this source is secret.
    pub masked: bool,
    /// Launch profile, when present.
    pub profile: Option<String>,
    /// Precedence rank.
    pub rank: usize,
}

/// A config key and its matching sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigRow {
    /// Project-relative directory that owns these values.
    pub scope: String,
    /// Display key.
    pub key: String,
    /// Sources in precedence order.
    pub sources: Vec<ConfigSource>,
}

fn classify(name: &str) -> Option<(ConfigKind, Option<String>, bool)> {
    let lower = name.to_ascii_lowercase();
    if lower == "launchsettings.json" {
        return Some((ConfigKind::Launch, None, false));
    }
    for (prefix, local) in [("appsettings", false), ("local.settings", true)] {
        if lower.starts_with(prefix) && lower.ends_with(".json") {
            let stem = chars_without_ascii_suffix(name, ".json")?;
            let suffix: String = stem.chars().skip(prefix.chars().count()).collect();
            if !suffix.is_empty() && !suffix.starts_with('.') {
                continue;
            }
            let rest = suffix.strip_prefix('.').unwrap_or(suffix.as_str());
            let environment = (!rest.is_empty())
                .then(|| rest.to_string())
                .filter(|value| !value.is_empty());
            return Some((ConfigKind::AppSettings, environment, local));
        }
    }
    if lower == ".env" {
        return Some((ConfigKind::Env, None, false));
    }
    if lower.starts_with(".env.") {
        let rest: String = name.chars().skip(5).collect();
        let local =
            rest.to_ascii_lowercase().ends_with(".local") || rest.eq_ignore_ascii_case("local");
        let environment = if rest.eq_ignore_ascii_case("local") {
            String::new()
        } else if local {
            chars_without_ascii_suffix(&rest, ".local").unwrap_or_default()
        } else {
            rest
        };
        return Some((
            ConfigKind::Env,
            (!environment.is_empty()).then_some(environment),
            local,
        ));
    }
    if lower.ends_with(".env") {
        let rest = chars_without_ascii_suffix(name, ".env")?;
        return Some((ConfigKind::Env, Some(rest), false));
    }
    None
}

fn chars_without_ascii_suffix(text: &str, suffix: &str) -> Option<String> {
    if !text.to_ascii_lowercase().ends_with(suffix) {
        return None;
    }
    let count = text.chars().count().checked_sub(suffix.chars().count())?;
    Some(text.chars().take(count).collect())
}

fn secret(key: &str, value: &str) -> bool {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for ch in key.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && previous_lower && !word.is_empty() {
                words.push(std::mem::take(&mut word).to_ascii_lowercase());
            }
            word.push(ch);
            previous_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        } else {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word).to_ascii_lowercase());
            }
            previous_lower = false;
        }
    }
    if !word.is_empty() {
        words.push(word.to_ascii_lowercase());
    }
    let secret_words = [
        "password",
        "passwd",
        "pwd",
        "pass",
        "passphrase",
        "secret",
        "secrets",
        "token",
        "tokens",
        "apikey",
        "accesskey",
        "secretkey",
        "key",
        "keys",
        "connectionstring",
        "connstr",
        "credential",
        "credentials",
        "bearer",
        "salt",
        "sas",
        "signature",
        "cert",
        "certificate",
        "pfx",
        "dsn",
        "auth",
        "authorization",
        "privatekey",
    ];
    let joined = words.concat();
    let key_secret = words
        .iter()
        .any(|word| secret_words.contains(&word.as_str()))
        || [
            "apikey",
            "accesskey",
            "secretkey",
            "privatekey",
            "connectionstring",
            "connstr",
            "credentials",
            "authorization",
            "signingkey",
            "encryptionkey",
        ]
        .iter()
        .any(|word| joined.contains(word));
    key_secret || secret_value(value)
}

fn secret_value(value: &str) -> bool {
    let value = value.trim();
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() == 3
        && parts[0].starts_with("eyJ")
        && parts[0].len() >= 11
        && parts[1].len() >= 8
    {
        return true;
    }
    let chars: Vec<char> = value.chars().collect();
    if (value.starts_with("ghp_")
        || value.starts_with("gho_")
        || value.starts_with("ghu_")
        || value.starts_with("ghs_")
        || value.starts_with("ghr_"))
        && chars.len() >= 24
    {
        return true;
    }
    if value.starts_with("github_pat_") && chars.len() >= 31 {
        return true;
    }
    let short_key: String = value.chars().take(2).collect();
    if matches!(short_key.as_str(), "sk" | "pk" | "rk")
        && value
            .chars()
            .nth(2)
            .is_some_and(|ch| ch == '-' || ch == '_')
        && chars.len() >= 20
    {
        return true;
    }
    if ["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-", "xoxd-"]
        .iter()
        .any(|prefix| value.starts_with(prefix))
        && chars.len() >= 16
    {
        return true;
    }
    if value.starts_with("AKIA")
        && chars.len() == 20
        && value
            .chars()
            .skip(4)
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit())
    {
        return true;
    }
    if value.starts_with("AIza") && chars.len() >= 34 {
        return true;
    }
    if value.starts_with("-----BEGIN") && value.contains("PRIVATE KEY-----") {
        return true;
    }
    if let Some((scheme, authority)) = value.split_once("://") {
        if !scheme.is_empty()
            && authority
                .split('/')
                .next()
                .is_some_and(|host| host.contains(':') && host.contains('@'))
        {
            return true;
        }
    }
    if value.chars().count() >= 40 && value.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return true;
    }
    value.chars().count() >= 40
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '/' | '_' | '-' | '='))
}

fn key_line(text: &str, key: &str, fallback: usize) -> usize {
    let last = key.rsplit(':').next().unwrap_or(key);
    let quoted = format!("\"{last}\"");
    text.lines()
        .position(|line| line.contains(&quoted))
        .map_or(fallback, |index| index.saturating_add(1))
}

fn json_without_comments(text: &str) -> String {
    let input: Vec<char> = text.chars().collect();
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;
    let mut quoted = false;
    let mut escaped = false;
    while index < input.len() {
        let current = input[index];
        if quoted {
            output.push(current);
            if escaped {
                escaped = false;
            } else if current == '\\' {
                escaped = true;
            } else if current == '"' {
                quoted = false;
            }
            index += 1;
            continue;
        }
        if current == '"' {
            quoted = true;
            output.push(current);
            index += 1;
        } else if current == '/' && input.get(index + 1) == Some(&'/') {
            output.push(' ');
            output.push(' ');
            index += 2;
            while index < input.len() && input[index] != '\n' {
                output.push(' ');
                index += 1;
            }
        } else if current == '/' && input.get(index + 1) == Some(&'*') {
            output.push(' ');
            output.push(' ');
            index += 2;
            while index < input.len()
                && !(input[index] == '*' && input.get(index + 1) == Some(&'/'))
            {
                let ch = input[index];
                output.push(if ch == '\n' { '\n' } else { ' ' });
                index += 1;
            }
            if index < input.len() {
                output.push(' ');
                output.push(' ');
                index += 2;
            }
        } else {
            output.push(current);
            index += 1;
        }
    }
    let mut cleaned = String::with_capacity(text.len());
    for (position, ch) in output.iter().copied().enumerate() {
        let trailing = ch == ','
            && output
                .iter()
                .skip(position + 1)
                .find(|next| !next.is_whitespace())
                .is_some_and(|next| *next == '}' || *next == ']');
        cleaned.push(if trailing { ' ' } else { ch });
    }
    cleaned
}

fn flatten_json(
    text: &str,
    value: &serde_json::Value,
    prefix: &str,
    mask_secrets: bool,
    entries: &mut Vec<ConfigEntry>,
) {
    match value {
        serde_json::Value::Object(items) => {
            for (key, value) in items {
                let full = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}:{key}")
                };
                flatten_json(text, value, &full, mask_secrets, entries);
            }
        }
        serde_json::Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                flatten_json(
                    text,
                    value,
                    &format!("{prefix}:{index}"),
                    mask_secrets,
                    entries,
                );
            }
        }
        _ => {
            let value = match value {
                serde_json::Value::String(value) => value.clone(),
                _ => value.to_string(),
            };
            let line = key_line(text, prefix, 1);
            let masked = mask_secrets && secret(prefix, &value);
            if entries.len() >= MAX_CONFIG_ENTRIES {
                return;
            }
            entries.push(ConfigEntry {
                key: prefix.to_string(),
                value: (!masked).then_some(value),
                masked,
                line,
                profile: None,
            });
        }
    }
}

fn json_depth_exceeds(value: &serde_json::Value, depth: usize) -> bool {
    if depth > 48 {
        return true;
    }
    match value {
        serde_json::Value::Object(items) => items
            .values()
            .any(|value| json_depth_exceeds(value, depth.saturating_add(1))),
        serde_json::Value::Array(items) => items
            .iter()
            .any(|value| json_depth_exceeds(value, depth.saturating_add(1))),
        _ => false,
    }
}

fn json_leaf_count(value: &serde_json::Value) -> usize {
    match value {
        serde_json::Value::Object(items) => items.values().fold(0_usize, |count, value| {
            count.saturating_add(json_leaf_count(value))
        }),
        serde_json::Value::Array(items) => items.iter().fold(0_usize, |count, value| {
            count.saturating_add(json_leaf_count(value))
        }),
        _ => 1,
    }
}

fn parse_env(text: &str, mask_secrets: bool) -> Vec<ConfigEntry> {
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    let mut entries = Vec::new();
    let mut index = 0;
    while index < lines.len() && entries.len() < MAX_CONFIG_ENTRIES {
        let start = index;
        let source = lines[index].trim();
        let line = source.strip_prefix("export ").unwrap_or(source);
        let Some((key, raw)) = line.split_once('=') else {
            index += 1;
            continue;
        };
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-')
        {
            index += 1;
            continue;
        }
        let mut value = raw.trim().to_string();
        let quote = value.chars().next();
        if matches!(quote, Some('\'' | '"')) && !value.chars().skip(1).any(|ch| Some(ch) == quote) {
            while index + 1 < lines.len() && !value.chars().skip(1).any(|ch| Some(ch) == quote) {
                index += 1;
                value.push('\n');
                value.push_str(lines[index]);
            }
        }
        if matches!(quote, Some('\'' | '"')) {
            value = value
                .chars()
                .skip(1)
                .take_while(|ch| Some(*ch) != quote)
                .collect();
        } else if let Some((plain, _)) = value.split_once(" #") {
            value = plain.trim().to_string();
        }
        let masked = mask_secrets && secret(key, &value);
        entries.push(ConfigEntry {
            key: key.to_string(),
            value: (!masked).then_some(value),
            masked,
            line: start.saturating_add(1),
            profile: None,
        });
        index += 1;
    }
    entries
}

fn parse_config(
    path: &str,
    text: &str,
    kind: ConfigKind,
    environment: Option<String>,
    local: bool,
    mask_secrets: bool,
) -> ConfigFile {
    let mut entries = Vec::new();
    let parsed = if kind != ConfigKind::Env {
        serde_json::from_str::<serde_json::Value>(&json_without_comments(
            text.trim_start_matches('\u{feff}'),
        ))
        .map_err(|error| {
            format!(
                "{} Line {}, column {}.",
                error,
                error.line(),
                error.column()
            )
        })
        .and_then(|value| {
            if json_depth_exceeds(&value, 0) {
                return Err("The nesting is too deep. Line 1, column 1.".to_string());
            }
            if json_leaf_count(&value) > MAX_CONFIG_ENTRIES {
                return Err(format!(
                    "More than {MAX_CONFIG_ENTRIES} settings in one file. Line 1, column 1."
                ));
            }
            flatten_json(text, &value, "", mask_secrets, &mut entries);
            Ok(())
        })
    } else {
        entries = parse_env(text, mask_secrets);
        Ok(())
    };
    if kind == ConfigKind::Launch && parsed.is_ok() {
        entries = entries
            .into_iter()
            .filter_map(|mut entry| {
                let rest = entry.key.strip_prefix("profiles:")?;
                let (profile, key) = rest.split_once(':')?;
                let resolved = key.strip_prefix("environmentVariables:").or_else(|| {
                    ["applicationUrl", "commandLineArgs", "launchUrl"]
                        .iter()
                        .find(|candidate| key == **candidate)
                        .copied()
                })?;
                let resolved = resolved.to_string();
                let profile = profile.to_string();
                entry.key = resolved;
                entry.profile = Some(profile);
                Some(entry)
            })
            .collect();
    }
    ConfigFile {
        path: path.to_string(),
        kind,
        environment,
        local,
        entries: if parsed.is_ok() { entries } else { Vec::new() },
        error: parsed.err(),
    }
}

/// Reads bounded appsettings, launchSettings, and dotenv files inside a project.
pub fn read_config(folder: &str) -> Result<Vec<ConfigFile>, String> {
    let root = Path::new(folder)
        .canonicalize()
        .map_err(|_| "The project folder could not be found.".to_string())?;
    let mut paths = config_paths(&root)?;
    paths.sort_by(|left, right| left.relative.cmp(&right.relative));
    let mut files = Vec::with_capacity(paths.len());
    for config_path in paths {
        let ConfigPath {
            relative: path,
            kind: config_kind,
            environment,
            local,
        } = config_path;
        let root_text = root.to_string_lossy().into_owned();
        let result = dawsha_files::existing_entry(&root_text, &path)
            .map_err(|_| "This config file could not be read.".to_string())
            .and_then(|(full, kind)| {
                if kind != dawsha_files::EntryKind::File {
                    return Err("This config file could not be read.".to_string());
                }
                let metadata = std::fs::metadata(&full)
                    .map_err(|_| "This config file could not be read.".to_string())?;
                if metadata.len() > MAX_CONFIG_BYTES {
                    return Err(
                        "This config file is larger than 512 KB, so it is not read.".to_string()
                    );
                }
                std::fs::read_to_string(Path::new(&full))
                    .map_err(|_| "This config file could not be read.".to_string())
            });
        files.push(match result {
            Ok(text) => parse_config(&path, &text, config_kind, environment, local, true),
            Err(error) => ConfigFile {
                path,
                kind: config_kind,
                environment,
                local,
                entries: Vec::new(),
                error: Some(error),
            },
        });
    }
    Ok(files)
}

fn config_paths(root: &Path) -> Result<Vec<ConfigPath>, String> {
    let skipped = [
        "node_modules",
        ".git",
        "bin",
        "obj",
        "dist",
        "out",
        "build",
        ".vs",
        ".idea",
        ".next",
        ".nuxt",
        "target",
        "vendor",
        "packages",
        ".venv",
        "venv",
        "__pycache__",
        "coverage",
    ];
    let mut queue = vec![(root.to_path_buf(), 0_usize)];
    let mut next = 0;
    let mut files = Vec::new();
    while next < queue.len() && next < MAX_CONFIG_DIRS && files.len() < MAX_CONFIG_FILES {
        let (folder, depth) = queue[next].clone();
        next += 1;
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) if !metadata.file_type().is_symlink() => metadata,
                _ => continue,
            };
            if metadata.is_dir() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if depth < MAX_CONFIG_DEPTH && !skipped.contains(&name.as_str()) {
                    queue.push((path, depth.saturating_add(1)));
                }
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some((kind, environment, local)) = classify(name) else {
                continue;
            };
            let relative = path
                .strip_prefix(root)
                .map_err(|_| "A config file is outside this project.".to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            files.push(ConfigPath {
                relative,
                kind,
                environment,
                local,
            });
            if files.len() >= MAX_CONFIG_FILES {
                break;
            }
        }
    }
    Ok(files)
}

/// Re-reads a masked value from its confined file when the user asks to reveal it.
pub fn reveal_config(folder: &str, path: &str, key: &str, line: usize) -> Result<String, String> {
    let (full, kind) = dawsha_files::existing_entry(folder, path)
        .map_err(|_| "That value could not be found.".to_string())?;
    if kind != dawsha_files::EntryKind::File {
        return Err("That value could not be found.".to_string());
    }
    let metadata =
        std::fs::metadata(&full).map_err(|_| "This config file could not be read.".to_string())?;
    if metadata.len() > MAX_CONFIG_BYTES {
        return Err("This config file is larger than 512 KB, so it is not read.".to_string());
    }
    let text = std::fs::read_to_string(full)
        .map_err(|_| "This config file could not be read.".to_string())?;
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let (kind, environment, local) =
        classify(name).ok_or_else(|| "That value could not be found.".to_string())?;
    let found = parse_config(path, &text, kind, environment, local, false)
        .entries
        .into_iter()
        .find(|entry| entry.line == line && entry.key.rsplit(':').next() == Some(key));
    found
        .and_then(|entry| entry.value)
        .ok_or_else(|| "The file changed, so the value moved. Reload the tab.".to_string())
}

fn profile_environment(file: &ConfigFile, profile: &str) -> Option<String> {
    file.entries
        .iter()
        .find(|entry| {
            entry.profile.as_deref() == Some(profile)
                && (entry.key.eq_ignore_ascii_case("ASPNETCORE_ENVIRONMENT")
                    || entry.key.eq_ignore_ascii_case("DOTNET_ENVIRONMENT"))
        })
        .and_then(|entry| entry.value.clone())
}

fn source_environment(file: &ConfigFile, entry: &ConfigEntry) -> Option<String> {
    if file.kind != ConfigKind::Launch {
        return file.environment.clone();
    }
    entry
        .profile
        .as_deref()
        .and_then(|profile| profile_environment(file, profile))
}

fn rank(file: &ConfigFile) -> usize {
    let base = match file.kind {
        ConfigKind::AppSettings => 10,
        ConfigKind::Env => 30,
        ConfigKind::Launch => 50,
    };
    base + usize::from(file.environment.is_some()) * 10 + usize::from(file.local)
}

fn scope_dir(file: &ConfigFile) -> String {
    let path = file.path.replace('\\', "/");
    let mut dir = path
        .rsplit_once('/')
        .map_or("", |(parent, _)| parent)
        .to_string();
    if file.kind == ConfigKind::Launch
        && dir
            .rsplit('/')
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("Properties"))
    {
        if let Some((parent, _)) = dir.rsplit_once('/') {
            dir = parent.to_string();
        } else {
            dir.clear();
        }
    }
    dir
}

/// Resolves each config key for the selected environment, retaining its overridden sources.
pub fn config_rows(files: &[ConfigFile], environment: &str) -> Vec<ConfigRow> {
    let mut rows: Vec<ConfigRow> = Vec::new();
    for file in files {
        let scope = scope_dir(file);
        for entry in &file.entries {
            let source_environment = source_environment(file, entry);
            if source_environment.as_deref().is_some_and(|source| {
                environment.is_empty() || !source.eq_ignore_ascii_case(environment)
            }) {
                continue;
            }
            let normalized = entry.key.replace("__", ":").to_ascii_lowercase();
            let row = rows.iter_mut().find(|row| {
                row.scope == scope && row.key.replace("__", ":").to_ascii_lowercase() == normalized
            });
            let source = ConfigSource {
                path: file.path.clone(),
                line: entry.line,
                environment: source_environment,
                value: entry.value.clone(),
                masked: entry.masked,
                profile: entry.profile.clone(),
                rank: rank(file),
            };
            if let Some(row) = row {
                row.sources.push(source);
            } else {
                rows.push(ConfigRow {
                    scope: scope.clone(),
                    key: entry.key.clone(),
                    sources: vec![source],
                });
            }
        }
    }
    for row in &mut rows {
        row.sources.sort_by_key(|source| (source.rank, source.line));
    }
    rows.sort_by(|left, right| {
        left.scope
            .to_ascii_lowercase()
            .cmp(&right.scope.to_ascii_lowercase())
            .then_with(|| {
                left.key
                    .to_ascii_lowercase()
                    .cmp(&right.key.to_ascii_lowercase())
            })
    });
    rows
}

/// Picks Development when present; otherwise config starts with base files only.
pub fn default_environment(files: &[ConfigFile]) -> String {
    environments(files)
        .iter()
        .find(|environment| environment.to_ascii_lowercase().starts_with("dev"))
        .cloned()
        .unwrap_or_default()
}

/// Returns the known environment names from files and launch profiles.
pub fn environments(files: &[ConfigFile]) -> Vec<String> {
    let mut environments: Vec<String> = files
        .iter()
        .filter_map(|file| file.environment.clone())
        .chain(files.iter().flat_map(|file| {
            file.entries.iter().filter_map(|entry| {
                entry
                    .profile
                    .as_deref()
                    .and_then(|profile| profile_environment(file, profile))
            })
        }))
        .collect();
    environments.sort_by_key(|name| name.to_ascii_lowercase());
    environments.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    environments
}
