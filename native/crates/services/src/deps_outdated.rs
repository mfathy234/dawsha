//! Outdated-package checks for npm, pnpm, Yarn, NuGet and pip: the parsers of each manager's report, the commands that check and update, and the names shown to people (shared/depsOutdated.ts).

use std::collections::HashSet;

use serde_json::Value;

use crate::patterns::{
    DEPS_LOCKFILE_RE, DEPS_MANIFEST_RE, DEPS_REQUIREMENTS_FILE_RE, NPM_PACKAGE_NAME_RE,
    PACKAGE_VERSION_RE, PLAIN_PACKAGE_NAME_RE,
};

const MAX_NAME: usize = 214;
const MAX_VERSION: usize = 64;
const PROJECT_LIMIT: usize = 12;

/// The package managers Dawsha checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepsManager {
    Npm,
    Pnpm,
    Yarn,
    Dotnet,
    Pip,
}

/// How far a version moves from the installed one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BumpKind {
    Major,
    Minor,
    Patch,
    Other,
}

/// A package manifest found in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepsProject {
    pub id: String,
    pub manager: DepsManager,
    /// The folder of the project, relative to the checkout ("" for the root).
    pub dir: String,
    /// The manifest, relative to the checkout.
    pub file: String,
    pub label: String,
}

/// One package that has a newer version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutdatedPackage {
    pub name: String,
    pub current: Option<String>,
    pub wanted: Option<String>,
    pub latest: String,
    pub change: BumpKind,
}

/// One command to run: the program and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepsCommand {
    pub program: &'static str,
    pub args: Vec<String>,
}

/// A package and the version to move it to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateTarget {
    pub name: String,
    pub version: String,
}

/// The name shown for a manager in the interface.
pub fn manager_label(manager: DepsManager) -> &'static str {
    match manager {
        DepsManager::Npm => "npm",
        DepsManager::Pnpm => "pnpm",
        DepsManager::Yarn => "Yarn",
        DepsManager::Dotnet => ".NET",
        DepsManager::Pip => "pip",
    }
}

/// True when a package name and version are safe to put in a command line: bounded, and not able to read as an option or shell syntax.
pub fn safe_package(manager: DepsManager, name: &str, version: &str) -> bool {
    let name_pattern = match manager {
        DepsManager::Npm | DepsManager::Pnpm | DepsManager::Yarn => NPM_PACKAGE_NAME_RE.as_ref(),
        DepsManager::Dotnet | DepsManager::Pip => PLAIN_PACKAGE_NAME_RE.as_ref(),
    };
    let (Some(name_pattern), Some(version_pattern)) = (name_pattern, PACKAGE_VERSION_RE.as_ref())
    else {
        return false;
    };
    name.len() <= MAX_NAME
        && version.len() <= MAX_VERSION
        && name_pattern.is_match(name)
        && version_pattern.is_match(version)
}

/// The commands that move the chosen packages to the chosen versions. Names and versions are checked before any command is built.
pub fn update_commands(
    manager: DepsManager,
    file: &str,
    targets: &[UpdateTarget],
) -> Result<Vec<DepsCommand>, String> {
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    if targets
        .iter()
        .any(|target| !safe_package(manager, &target.name, &target.version))
    {
        return Err("A package name or version is not valid.".to_string());
    }
    let specs: Vec<String> = targets
        .iter()
        .map(|target| format!("{}@{}", target.name, target.version))
        .collect();
    let with_specs = |program: &'static str, verb: &str| {
        let mut args = vec![verb.to_string()];
        args.extend(specs.iter().cloned());
        vec![DepsCommand { program, args }]
    };
    Ok(match manager {
        DepsManager::Npm => with_specs("npm", "install"),
        DepsManager::Pnpm => with_specs("pnpm", "update"),
        DepsManager::Yarn => with_specs("yarn", "upgrade"),
        DepsManager::Dotnet => targets
            .iter()
            .map(|target| DepsCommand {
                program: "dotnet",
                args: vec![
                    "add".into(),
                    file.into(),
                    "package".into(),
                    target.name.clone(),
                    "--version".into(),
                    target.version.clone(),
                ],
            })
            .collect(),
        DepsManager::Pip => {
            let mut args = vec![
                "-m".to_string(),
                "pip".into(),
                "install".into(),
                "--upgrade".into(),
            ];
            args.extend(
                targets
                    .iter()
                    .map(|target| format!("{}=={}", target.name, target.version)),
            );
            vec![DepsCommand {
                program: "python",
                args,
            }]
        }
    })
}

fn quote_if_needed(arg: &str) -> String {
    if arg.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", arg.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

/// The command as a person reads it, with spaces and quotes escaped.
pub fn display_command(command: &DepsCommand) -> String {
    std::iter::once(command.program.to_string())
        .chain(command.args.iter().map(|arg| quote_if_needed(arg)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Folder names a project scan never looks inside.
pub fn is_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules"
            | ".git"
            | "bin"
            | "obj"
            | "dist"
            | "out"
            | "build"
            | ".vs"
            | ".idea"
            | ".next"
            | ".nuxt"
            | "target"
            | "vendor"
            | ".venv"
            | "venv"
            | "__pycache__"
            | "coverage"
    )
}

fn dir_of(path: &str) -> &str {
    path.rfind('/').map_or("", |index| &path[..index])
}

fn base_of(path: &str) -> &str {
    path.rfind('/').map_or(path, |index| &path[index + 1..])
}

/// Package projects found among the files of a checkout (paths relative to it, with forward slashes), at most twelve.
pub fn detect_projects(files: &[String]) -> Vec<DepsProject> {
    detect_projects_up_to(files, PROJECT_LIMIT)
}

/// As [`detect_projects`], with an explicit limit.
pub fn detect_projects_up_to(files: &[String], limit: usize) -> Vec<DepsProject> {
    let set: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut sorted: Vec<&str> = files.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    let mut projects = Vec::new();
    for file in sorted {
        let base = base_of(file);
        let dir = dir_of(file);
        let at = |name: &str| {
            if dir.is_empty() {
                name.to_string()
            } else {
                format!("{dir}/{name}")
            }
        };
        let name_of = |fallback: &str| {
            if dir.is_empty() {
                fallback.to_string()
            } else {
                dir.to_string()
            }
        };
        if base == "package.json" {
            let manager = if set.contains(at("pnpm-lock.yaml").as_str()) {
                DepsManager::Pnpm
            } else if set.contains(at("yarn.lock").as_str()) {
                DepsManager::Yarn
            } else {
                DepsManager::Npm
            };
            projects.push(DepsProject {
                id: format!("{}:{file}", manager_id(manager)),
                manager,
                dir: dir.to_string(),
                file: file.to_string(),
                label: name_of("package.json"),
            });
        } else if is_dotnet_project(base) {
            projects.push(DepsProject {
                id: format!("dotnet:{file}"),
                manager: DepsManager::Dotnet,
                dir: dir.to_string(),
                file: file.to_string(),
                label: file.to_string(),
            });
        } else if base == "requirements.txt"
            || (base == "pyproject.toml" && !set.contains(at("requirements.txt").as_str()))
        {
            projects.push(DepsProject {
                id: format!("pip:{file}"),
                manager: DepsManager::Pip,
                dir: dir.to_string(),
                file: file.to_string(),
                label: name_of(base),
            });
        }
    }
    projects.truncate(limit);
    projects
}

/// The short name a manager goes by in a project id.
pub fn manager_id(manager: DepsManager) -> &'static str {
    match manager {
        DepsManager::Npm => "npm",
        DepsManager::Pnpm => "pnpm",
        DepsManager::Yarn => "yarn",
        DepsManager::Dotnet => "dotnet",
        DepsManager::Pip => "pip",
    }
}

fn is_dotnet_project(base: &str) -> bool {
    let lower = base.to_ascii_lowercase();
    lower.ends_with(".csproj") || lower.ends_with(".fsproj") || lower.ends_with(".vbproj")
}

/// True when a relative path is a manifest, a lock file or a requirements file the scan keeps.
pub fn is_project_file(path: &str) -> bool {
    let base = base_of(path);
    DEPS_MANIFEST_RE
        .as_ref()
        .is_some_and(|re| re.is_match(base))
        || DEPS_LOCKFILE_RE
            .as_ref()
            .is_some_and(|re| re.is_match(path))
        || DEPS_REQUIREMENTS_FILE_RE
            .as_ref()
            .is_some_and(|re| re.is_match(path))
}

/// The message of an npm or pnpm failure that came back as JSON (`{"error":{"summary":...}}`), or `None`.
pub fn npm_outdated_error(output: &str) -> Option<String> {
    let value: Value = serde_json::from_str(output.trim()).ok()?;
    let error = value.as_object()?.get("error")?.as_object()?;
    let text_of = |key: &str| error.get(key).and_then(Value::as_str).map(str::to_string);
    Some(
        text_of("summary")
            .or_else(|| text_of("detail"))
            .or_else(|| text_of("code"))
            .unwrap_or_else(|| "The check failed.".to_string()),
    )
}

/// Package names for a button or a sentence: all of them up to two, then "and N more".
pub fn names_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [first, second, rest @ ..] => format!("{first}, {second} and {} more", rest.len()),
    }
}

/// How long ago a check ran, in words: "just now" or "N min ago".
pub fn ago_text(at: i64, now: i64) -> String {
    let minutes = (now - at).div_euclid(60_000);
    if minutes < 1 {
        "just now".to_string()
    } else {
        format!("{minutes} min ago")
    }
}

pub use crate::deps_parse::{
    bump_kind, check_command, normalise_pip_name, parse_dotnet_outdated, parse_npm_outdated,
    parse_outdated, parse_pip_outdated, parse_yarn_outdated, requirement_names,
};
