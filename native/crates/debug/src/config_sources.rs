//! Run configurations from Cargo manifests and `.vscode/launch.json`. Both are only read.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use dawsha_services::run_jsonc::parse_run_json;
use serde_json::Value;
use toml_edit::{DocumentMut, Item};

use crate::config_detect::{quote, split_command_line};
use crate::configs::{
    dotnet_config, env_of, posix_dirname, posix_join, read_text, ResolvedConfig, TestLaunch,
};
use crate::model::{ConfigKind, RunConfig};

fn config(id: String, name: String, app: String, source: &str, kind: ConfigKind) -> RunConfig {
    RunConfig {
        id,
        name,
        app,
        group: String::new(),
        group_short: String::new(),
        kind,
        source: source.to_string(),
        cwd: ".".to_string(),
        url: None,
        can_debug: false,
        can_hot: false,
        custom: false,
        entry: None,
        command: String::new(),
        args: String::new(),
        env: Vec::new(),
    }
}

fn joined(words: &[String]) -> String {
    words
        .iter()
        .map(|word| quote(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The programs a crate builds: its `[[bin]]` entries, `src/main.rs` and `src/bin`.
pub(crate) fn cargo_configs(root: &Path, manifest: &str) -> Vec<ResolvedConfig> {
    let Some(document) =
        read_text(root, manifest).and_then(|text| text.parse::<DocumentMut>().ok())
    else {
        return Vec::new();
    };
    let Some(package) = document.get("package").and_then(Item::as_table_like) else {
        return Vec::new();
    };
    let Some(app) = package.get("name").and_then(Item::as_str) else {
        return Vec::new();
    };
    let dir = posix_dirname(manifest);
    let mut bins = BTreeSet::new();
    let mut main_named = false;
    if let Some(entries) = document.get("bin").and_then(Item::as_array_of_tables) {
        for entry in entries {
            if let Some(name) = entry.get("name").and_then(Item::as_str) {
                bins.insert(name.to_string());
            }
            main_named |= entry.get("path").and_then(Item::as_str) == Some("src/main.rs");
        }
    }
    if package.get("autobins").and_then(Item::as_bool) != Some(false) {
        if !main_named && root.join(posix_join(&dir, "src/main.rs")).is_file() {
            bins.insert(app.to_string());
        }
        let extra = fs::read_dir(root.join(posix_join(&dir, "src/bin")));
        for entry in extra.into_iter().flatten().flatten() {
            let path = entry.path();
            let single = path.extension().is_some_and(|ext| ext == "rs") && path.is_file();
            if single || path.join("main.rs").is_file() {
                if let Some(stem) = path.file_stem() {
                    bins.insert(stem.to_string_lossy().into_owned());
                }
            }
        }
    }
    bins.into_iter()
        .filter(|bin| !bin.is_empty() && !bin.starts_with('-'))
        .map(|bin| {
            let mut words = vec!["run".to_string()];
            if dir != "." {
                words.extend(["--manifest-path".to_string(), manifest.to_string()]);
            }
            words.extend(["--bin".to_string(), bin.clone()]);
            let mut base = config(
                format!("{manifest}#{bin}"),
                format!("{app}: {bin}"),
                app.to_string(),
                manifest,
                ConfigKind::Cargo,
            );
            base.group = "Rust: Cargo binaries".to_string();
            base.group_short = "Cargo".to_string();
            base.command = "cargo".to_string();
            base.args = joined(&words);
            ResolvedConfig::new(base)
        })
        .collect()
}

/// Puts the workspace folder in place; None when another variable is left.
fn filled(text: &str, base: &str) -> Option<String> {
    let text = text
        .replace("${workspaceFolder}", base)
        .replace("${workspaceRoot}", base);
    (!text.contains("${")).then_some(text)
}

/// A path that stays inside the checkout, relative to it.
fn inside(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    if path.starts_with('/') || path.contains(':') {
        return None;
    }
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.contains(&"..") {
        return None;
    }
    Some(if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    })
}

/// `path` as it reads from the folder `cwd`; both are relative to the checkout.
fn from_folder(path: &str, cwd: &str) -> String {
    if cwd == "." {
        return path.to_string();
    }
    match path.strip_prefix(&format!("{cwd}/")) {
        Some(rest) => rest.to_string(),
        None => format!("{}{path}", "../".repeat(cwd.split('/').count())),
    }
}

fn words(value: Option<&Value>, base: &str) -> Option<Vec<String>> {
    match value {
        None => Some(Vec::new()),
        Some(Value::String(line)) => filled(line, base).map(|line| split_command_line(&line)),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().and_then(|text| filled(text, base)))
            .collect(),
        Some(_) => None,
    }
}

/// The `launch` entries of one launch.json that can be started without an editor's own variables.
pub(crate) fn launch_configs(root: &Path, file: &str, projects: &[String]) -> Vec<ResolvedConfig> {
    let Some(json) = read_text(root, file).and_then(|text| parse_run_json(&text).ok()) else {
        return Vec::new();
    };
    let base = posix_dirname(&posix_dirname(file));
    let mut seen = BTreeSet::new();
    json.get("configurations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| launch_config(root, file, &base, entry, projects))
        .filter(|found| seen.insert(found.base.id.clone()))
        .collect()
}

fn launch_config(
    root: &Path,
    file: &str,
    base: &str,
    entry: &Value,
    projects: &[String],
) -> Option<ResolvedConfig> {
    let text = |key: &str| entry.get(key).and_then(Value::as_str);
    if text("request") != Some("launch") {
        return None;
    }
    let name = text("name").filter(|name| !name.is_empty() && name.len() <= 200)?;
    let kind = text("type")?;
    let cwd = match text("cwd") {
        Some(cwd) => inside(&filled(cwd, base)?)?,
        None => inside(base)?,
    };
    let program = match text("program") {
        Some(program) => Some(inside(&filled(program, base)?)?),
        None => None,
    };
    let args = words(entry.get("args"), base)?;
    let runtime = text("runtimeExecutable");
    let runtime_args = words(entry.get("runtimeArgs"), base)?;
    let mut env = env_of(entry.get("env"));
    env.retain_mut(|(_, value)| match filled(value, base) {
        Some(next) => {
            *value = next;
            true
        }
        None => false,
    });
    let id = format!("{file}#{name}");
    let shell = |kind| {
        let mut public = config(id.clone(), name.to_string(), name.to_string(), file, kind);
        public.cwd = cwd.clone();
        public.env = env.clone();
        public
    };
    let mut found = match kind {
        "node" | "pwa-node" => {
            let mut public = shell(ConfigKind::Node);
            let manager = runtime.filter(|exe| ["npm", "yarn", "pnpm"].contains(exe));
            let script = manager
                .filter(|_| runtime_args.first().map(String::as_str) == Some("run"))
                .and_then(|_| runtime_args.get(1).cloned());
            let command = match (runtime, &program) {
                (Some(runtime), _) => runtime.to_string(),
                (None, Some(_)) => "node".to_string(),
                (None, None) => return None,
            };
            let mut line = runtime_args.clone();
            if let Some(program) = &program {
                line.push(from_folder(program, &cwd));
            }
            line.extend(args.iter().cloned());
            public.command = command;
            public.args = joined(&line);
            let plain = runtime.is_none() && runtime_args.is_empty();
            public.can_debug = plain || script.is_some();
            let test_launch = program.filter(|_| plain).map(|program| TestLaunch {
                program,
                args: args.clone(),
            });
            ResolvedConfig {
                manager: manager.map(str::to_string),
                script,
                test_launch,
                ..ResolvedConfig::new(public)
            }
        }
        "python" | "debugpy" => {
            let mut public = shell(ConfigKind::Python);
            let mut line = match (&program, text("module")) {
                (Some(program), _) => vec![from_folder(program, &cwd)],
                (None, Some(module)) => vec!["-m".to_string(), module.to_string()],
                (None, None) => return None,
            };
            line.extend(args.iter().cloned());
            public.command = if cfg!(windows) { "python" } else { "python3" }.to_string();
            public.args = joined(&line);
            public.can_debug = program.is_some();
            ResolvedConfig {
                py_file: program,
                ..ResolvedConfig::new(public)
            }
        }
        "coreclr" => {
            let program = program?;
            let stem = Path::new(&program)
                .file_stem()?
                .to_string_lossy()
                .into_owned();
            let project = projects.iter().find(|project| {
                Path::new(project)
                    .file_stem()
                    .is_some_and(|found| found.eq_ignore_ascii_case(&stem))
            });
            match project {
                Some(project) => {
                    let mut built = dotnet_config(root, project, None, None, &BTreeMap::new());
                    let mut line = vec![built.base.args.clone()];
                    if !args.is_empty() {
                        line.push(format!("-- {}", joined(&args)));
                    }
                    built.base.id = id.clone();
                    built.base.name = name.to_string();
                    built.base.source = file.to_string();
                    built.base.args = line.join(" ");
                    built.base.env = env.clone();
                    built.base.can_hot = false;
                    built.app_args = args;
                    built
                }
                None => {
                    let mut public = shell(ConfigKind::Net);
                    let mut line = vec![from_folder(&program, &cwd)];
                    line.extend(args.iter().cloned());
                    public.command = "dotnet".to_string();
                    public.args = joined(&line);
                    ResolvedConfig::new(public)
                }
            }
        }
        _ => return None,
    };
    found.base.group = "launch.json".to_string();
    found.base.group_short = "launch.json".to_string();
    found.needs_trust = true;
    Some(found)
}
