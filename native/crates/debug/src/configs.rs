//! Run configurations of a checkout: detected from its project files and merged with the saved `.dawsha/run.json` (configs.ts).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use dawsha_services::run_commands::RunCommand;
use dawsha_services::run_discovery::{discover_run_commands, DiscoveryOptions};
use dawsha_services::run_jsonc::parse_run_json;
use dawsha_services::run_manifest::{
    has_unresolved_settings, is_runnable, is_test_project, strip_xml_comments,
};
use dawsha_services::run_paths::{plain_path, run_path};
use serde_json::Value;

use crate::config_detect::{
    find_entry_line, first_url, guess_script_url, parse_compose_services, quote, split_command_line,
};
use crate::config_file::{
    custom_id, from_input, read_for_change, read_stored, write_stored, StoredConfig, RUN_FILE,
};
use crate::config_scan::scan;
use crate::config_sources::{cargo_configs, launch_configs};
use crate::model::{ConfigKind, CustomConfigInput, EntryPoint, RunConfig, RunConfigList};
use crate::DebugResult;

const MAX_SOURCE: u64 = 262_144;
const SCRIPTS: [&str; 4] = ["dev", "start", "serve", "preview"];
const PYTHON_FILES: [&str; 3] = ["main.py", "app.py", "manage.py"];

/// A test runner started under the debugger: the script it runs and its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestLaunch {
    pub program: String,
    pub args: Vec<String>,
}

/// A configuration with what the run service needs to build its launches. The UI gets only `base`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    pub base: RunConfig,
    pub project: Option<String>,
    pub profile: Option<String>,
    /// Arguments after `--` from launchSettings (commandLineArgs).
    pub app_args: Vec<String>,
    pub manager: Option<String>,
    pub script: Option<String>,
    pub py_file: Option<String>,
    /// A JavaScript test runner started under the debugger.
    pub test_launch: Option<TestLaunch>,
    /// Committed commands Dawsha did not work out itself (launch.json): asked about before the first run.
    pub needs_trust: bool,
}

impl ResolvedConfig {
    /// A configuration with only its public part set.
    pub fn new(base: RunConfig) -> Self {
        Self {
            base,
            project: None,
            profile: None,
            app_args: Vec::new(),
            manager: None,
            script: None,
            py_file: None,
            test_launch: None,
            needs_trust: false,
        }
    }
}

/// Forward slashes, the last segment of a path.
fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The directory part of a forward-slash path, `.` when there is none.
pub(crate) fn posix_dirname(path: &str) -> String {
    match path.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => dir.to_string(),
        _ => ".".to_string(),
    }
}

/// Joins a directory and a file name with forward slashes; a `.` directory is dropped.
pub fn posix_join(dir: &str, file: &str) -> String {
    if dir == "." || dir.is_empty() {
        file.to_string()
    } else {
        format!("{dir}/{file}")
    }
}

/// Reads a file of the checkout as text, or None when it is missing, too large or not readable.
pub fn read_text(root: &Path, rel: &str) -> Option<String> {
    let file = run_path(root, rel, false).ok()?;
    let mut handle = File::open(file).ok()?;
    let mut buffer = Vec::new();
    handle
        .by_ref()
        .take(MAX_SOURCE + 1)
        .read_to_end(&mut buffer)
        .ok()?;
    if buffer.len() as u64 > MAX_SOURCE {
        return None;
    }
    Some(String::from_utf8_lossy(&buffer).into_owned())
}

pub(crate) fn env_of(value: Option<&Value>) -> Vec<(String, String)> {
    let Some(map) = value.and_then(Value::as_object) else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(key, entry)| entry.as_str().map(|text| (key.clone(), text.to_string())))
        .filter(|(key, _)| {
            let mut chars = key.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .collect()
}

fn solution_name(root: &Path) -> Option<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names.into_iter().find(|name| {
        let lower = name.to_ascii_lowercase();
        lower.ends_with(".sln") || lower.ends_with(".slnx")
    })
}

fn compose_files(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| is_compose_name(name))
        .collect();
    names.sort();
    names.truncate(6);
    names
}

fn is_compose_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let stem = lower
        .strip_suffix(".yml")
        .or_else(|| lower.strip_suffix(".yaml"));
    let Some(stem) = stem else { return false };
    let core = stem.strip_prefix("docker-").unwrap_or(stem);
    core == "compose"
        || core.strip_prefix("compose.").is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

fn read_profiles(root: &Path, project: &str) -> BTreeMap<String, Value> {
    let Some(text) = read_text(
        root,
        &posix_join(&posix_dirname(project), "Properties/launchSettings.json"),
    ) else {
        return BTreeMap::new();
    };
    let Ok(json) = parse_run_json(&text) else {
        return BTreeMap::new();
    };
    json.get("profiles")
        .and_then(Value::as_object)
        .map(|profiles| {
            profiles
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// A C# project's configurations: one for each `Project` launch profile, or one without a profile.
/// A project that needs evaluating is listed only when it has a profile to start.
fn project_configs(
    root: &Path,
    project: &str,
    sln: Option<&str>,
    warnings: &mut Vec<String>,
) -> Vec<ResolvedConfig> {
    let Some(text) = read_text(root, project) else {
        return Vec::new();
    };
    let Ok(xml) = strip_xml_comments(&text) else {
        return Vec::new();
    };
    if is_test_project(&xml).unwrap_or(true) {
        return Vec::new();
    }
    let unresolved = has_unresolved_settings(&xml).unwrap_or(true);
    let runnable = is_runnable(&xml).unwrap_or(false);
    if !runnable && !unresolved {
        return Vec::new();
    }
    let profiles = read_profiles(root, project);
    let names: Vec<&String> = profiles
        .iter()
        .filter(|(name, value)| {
            value.get("commandName").and_then(Value::as_str) == Some("Project")
                && name.len() <= 200
                && !name.contains(['\0', '\r', '\n'])
        })
        .map(|(name, _)| name)
        .collect();
    let choices: Vec<Option<&String>> = if !names.is_empty() {
        names.into_iter().map(Some).collect()
    } else if unresolved {
        warnings.push(format!(
            "{project}: complex or unresolved project settings; add a custom command if runnable."
        ));
        return Vec::new();
    } else {
        vec![None]
    };
    choices
        .into_iter()
        .map(|profile| dotnet_config(root, project, profile, sln, &profiles))
        .collect()
}

pub(crate) fn dotnet_config(
    root: &Path,
    project: &str,
    profile_name: Option<&String>,
    sln: Option<&str>,
    profiles: &BTreeMap<String, Value>,
) -> ResolvedConfig {
    let project = project.to_string();
    let profile_name = profile_name.cloned();
    let profile = profile_name.as_ref().and_then(|name| profiles.get(name));
    let mut args: Vec<String> = vec!["run".into(), "--project".into(), project.clone()];
    match &profile_name {
        Some(name) => args.extend(["--launch-profile".to_string(), name.clone()]),
        None => args.push("--no-launch-profile".to_string()),
    }
    let app = basename(&project)
        .strip_suffix(".csproj")
        .or_else(|| basename(&project).strip_suffix(".CSPROJ"))
        .unwrap_or(basename(&project))
        .to_string();
    let app_args = profile
        .and_then(|value| value.get("commandLineArgs"))
        .and_then(Value::as_str)
        .map(split_command_line)
        .unwrap_or_default();
    let entry_path = posix_join(&posix_dirname(&project), "Program.cs");
    let line = read_text(root, &entry_path).and_then(|text| find_entry_line(&text));
    let url = profile
        .and_then(|value| value.get("applicationUrl"))
        .and_then(Value::as_str)
        .and_then(first_url);
    let mut words: Vec<String> = args.iter().map(|arg| quote(arg)).collect();
    if !app_args.is_empty() {
        words.push("--".to_string());
        words.extend(app_args.iter().map(|arg| quote(arg)));
    }
    let base = RunConfig {
        id: format!("{project}#{}", profile_name.as_deref().unwrap_or("project")),
        name: profile_name
            .as_ref()
            .map_or_else(|| app.clone(), |name| format!("{app} ({name})")),
        app: app.clone(),
        group: match profile_name {
            Some(_) => ".NET: launchSettings.json".to_string(),
            None => format!(".NET: projects in {}", sln.unwrap_or("this folder")),
        },
        group_short: if profile_name.is_some() {
            ".NET profile"
        } else {
            ".NET project"
        }
        .to_string(),
        kind: ConfigKind::Net,
        source: project.clone(),
        cwd: ".".to_string(),
        url,
        can_debug: true,
        can_hot: true,
        custom: false,
        entry: line.map(|line| EntryPoint {
            path: entry_path,
            line,
        }),
        command: "dotnet".to_string(),
        args: words.join(" "),
        env: env_of(profile.and_then(|value| value.get("environmentVariables"))),
    };
    ResolvedConfig {
        project: Some(project),
        profile: profile_name,
        app_args,
        ..ResolvedConfig::new(base)
    }
}

fn package_config(
    root: &Path,
    command: &RunCommand,
    args: &[String],
    package: &Value,
) -> ResolvedConfig {
    let script = args[1].clone();
    let dir = posix_dirname(&command.source);
    let app = package
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if dir == "." {
                root.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                basename(&dir).to_string()
            }
        });
    let script_text = package
        .get("scripts")
        .and_then(|scripts| scripts.get(&script))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let main = package
        .get("main")
        .and_then(Value::as_str)
        .filter(|main| {
            main.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '-'))
                && !main.is_empty()
                && !main.contains("..")
        })
        .map(|main| posix_join(&dir, main));
    let base = RunConfig {
        id: format!("{}#{script}", command.source),
        name: format!("{app}: {script}"),
        app: app.clone(),
        group: "Node: package.json scripts".to_string(),
        group_short: "Node script".to_string(),
        kind: ConfigKind::Node,
        source: command.source.clone(),
        cwd: command.cwd.clone(),
        url: guess_script_url(script_text),
        can_debug: true,
        can_hot: false,
        custom: false,
        entry: main.map(|path| EntryPoint { path, line: 1 }),
        command: command
            .executable
            .clone()
            .unwrap_or_else(|| "npm".to_string()),
        args: args
            .iter()
            .map(|arg| quote(arg))
            .collect::<Vec<_>>()
            .join(" "),
        env: Vec::new(),
    };
    ResolvedConfig {
        manager: command.executable.clone(),
        script: Some(script),
        ..ResolvedConfig::new(base)
    }
}

fn compose_config(name: &str, service: &str) -> ResolvedConfig {
    ResolvedConfig::new(RunConfig {
        id: format!("{name}#{service}"),
        name: format!("{service} (compose)"),
        app: service.to_string(),
        group: format!("Docker Compose: {name}"),
        group_short: "Compose service".to_string(),
        kind: ConfigKind::Docker,
        source: name.to_string(),
        cwd: ".".to_string(),
        url: None,
        can_debug: false,
        can_hot: false,
        custom: false,
        entry: None,
        command: "docker".to_string(),
        args: format!("compose -f {} up {service}", quote(name)),
        env: Vec::new(),
    })
}

fn python_config(file: &str) -> ResolvedConfig {
    let args = if file == "manage.py" {
        format!("{file} runserver")
    } else {
        file.to_string()
    };
    let base = RunConfig {
        id: format!("{file}#python"),
        name: format!("Python: {file}"),
        app: file.trim_end_matches(".py").to_string(),
        group: "Python: scripts".to_string(),
        group_short: "Python".to_string(),
        kind: ConfigKind::Python,
        source: file.to_string(),
        cwd: ".".to_string(),
        url: None,
        can_debug: true,
        can_hot: false,
        custom: false,
        entry: Some(EntryPoint {
            path: file.to_string(),
            line: 1,
        }),
        command: if cfg!(windows) { "python" } else { "python3" }.to_string(),
        args,
        env: Vec::new(),
    };
    ResolvedConfig {
        py_file: Some(file.to_string()),
        ..ResolvedConfig::new(base)
    }
}

/// The most configurations one checkout offers.
const MAX_CONFIGS: usize = 500;

/// Finds the configurations a checkout offers, without the saved ones. Returns them with the warnings discovery raised.
/// Nothing is run or evaluated: project files are only read.
pub fn detect_configs(folder: &str) -> DebugResult<(Vec<ResolvedConfig>, Vec<String>)> {
    let root = plain_path(fs::canonicalize(folder)?);
    let found = scan(&root);
    let mut warnings = Vec::new();
    if found.limited {
        warnings.push("The project is very large; some configurations may be missing.".to_string());
    }
    let sln = solution_name(&root);
    let mut configs = Vec::new();
    let mut sources: Vec<&String> = found.projects.iter().chain(&found.packages).collect();
    sources.sort();
    for source in sources {
        if is_package_manifest(source) {
            package_configs(&root, source, &mut configs, &mut warnings);
        } else {
            configs.extend(project_configs(
                &root,
                source,
                sln.as_deref(),
                &mut warnings,
            ));
        }
    }
    for manifest in &found.crates {
        configs.extend(cargo_configs(&root, manifest));
    }
    for file in &found.launch {
        configs.extend(launch_configs(&root, file, &found.projects));
    }
    for name in compose_files(&root) {
        let text = read_text(&root, &name).unwrap_or_default();
        for service in parse_compose_services(&text) {
            configs.push(compose_config(&name, &service));
        }
    }
    for file in PYTHON_FILES {
        if read_text(&root, file).is_some() {
            configs.push(python_config(file));
        }
    }
    configs.truncate(MAX_CONFIGS);
    warnings.truncate(60);
    Ok((configs, warnings))
}

/// The dev, start, serve and preview scripts of one package.json.
fn package_configs(
    root: &Path,
    source: &str,
    configs: &mut Vec<ResolvedConfig>,
    warnings: &mut Vec<String>,
) {
    let options = DiscoveryOptions {
        config: Some(source.to_string()),
        ..DiscoveryOptions::default()
    };
    let Ok(detected) = discover_run_commands(root, &options) else {
        return;
    };
    warnings.extend(detected.warnings);
    let package: Value = read_text(root, source)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    for command in &detected.commands {
        let args = command.args.clone().unwrap_or_default();
        if args.first().map(String::as_str) == Some("run")
            && args
                .get(1)
                .is_some_and(|script| SCRIPTS.contains(&script.as_str()))
        {
            configs.push(package_config(root, command, &args, &package));
        }
    }
}

/// Whether a project-relative config source names the package manifest as its whole file name.
pub fn is_package_manifest(source: &str) -> bool {
    source
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("package.json"))
}

/// A saved configuration applied over its detected base, or on its own when there is none.
fn apply_stored(base: Option<&ResolvedConfig>, stored: &StoredConfig) -> ResolvedConfig {
    let common = |config: &mut RunConfig| {
        config.name = stored.name.clone();
        config.command = stored.command.clone();
        config.args = stored.args.clone();
        config.env = stored.env.clone();
        config.cwd = stored.cwd.clone();
        config.custom = true;
        if stored.url.is_some() {
            config.url = stored.url.clone();
        }
    };
    match base {
        Some(base) => {
            let mut next = base.clone();
            common(&mut next.base);
            next
        }
        None => {
            let mut config = RunConfig {
                id: stored.id.clone(),
                name: stored.name.clone(),
                app: stored.name.clone(),
                group: "Custom".to_string(),
                group_short: "Custom".to_string(),
                kind: ConfigKind::Custom,
                source: RUN_FILE.to_string(),
                cwd: stored.cwd.clone(),
                url: None,
                can_debug: false,
                can_hot: false,
                custom: true,
                entry: None,
                command: String::new(),
                args: String::new(),
                env: Vec::new(),
            };
            common(&mut config);
            ResolvedConfig::new(config)
        }
    }
}

/// Every configuration a checkout offers: detected ones with saved overrides applied, then the saved ones of their own.
pub fn list_configs(folder: &str) -> DebugResult<(Vec<ResolvedConfig>, Vec<String>)> {
    let (mut configs, mut warnings) = detect_configs(folder)?;
    let (stored, warning) = read_stored(folder);
    warnings.extend(warning);
    let originals = configs.clone();
    for item in &stored {
        let base = originals.iter().find(|config| config.base.id == item.id);
        let next = apply_stored(base, item);
        match configs.iter().position(|config| config.base.id == item.id) {
            Some(index) if base.is_some() => configs[index] = next,
            _ => configs.push(next),
        }
    }
    Ok((configs, warnings))
}

/// The UI's part of a configuration.
pub fn public_config(config: &ResolvedConfig) -> RunConfig {
    config.base.clone()
}

/// The configurations for the run bar. The selected one stays when it still exists; otherwise the first one is chosen.
pub fn config_list(folder: &str, selected: Option<&str>) -> DebugResult<RunConfigList> {
    let (configs, warnings) = list_configs(folder)?;
    let valid = match selected {
        Some(id) if configs.iter().any(|config| config.base.id == id) => Some(id.to_string()),
        _ => configs.first().map(|config| config.base.id.clone()),
    };
    Ok(RunConfigList {
        configs: configs.iter().map(public_config).collect(),
        warnings,
        selected: valid,
    })
}

/// Saves a configuration into `.dawsha/run.json`. Editing a detected one stores an override under its id.
pub fn save_config(folder: &str, input: &CustomConfigInput) -> DebugResult<String> {
    let stored = read_for_change(folder)?;
    let id = input.id.clone().unwrap_or_else(|| custom_id(&input.name));
    let next = from_input(input, &id)?;
    let mut items: Vec<StoredConfig> = stored.into_iter().filter(|item| item.id != id).collect();
    items.push(next);
    write_stored(folder, &items)?;
    Ok(id)
}

/// Removes a saved configuration.
pub fn remove_config(folder: &str, id: &str) -> DebugResult<()> {
    let stored = read_for_change(folder)?;
    let items: Vec<StoredConfig> = stored.into_iter().filter(|item| item.id != id).collect();
    write_stored(folder, &items)
}
