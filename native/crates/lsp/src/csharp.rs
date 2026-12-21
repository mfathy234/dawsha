//! Finds the solution that owns a C# file and installs csharp-ls through the dotnet SDK. The server itself runs in the host.

use crate::executables::{home_dir, resolve_executable};
use crate::launch::{run_tool, ToolOutput};
use dawsha_git::{normalize_lexically, real_path};
use dawsha_workspace::contains_project_path;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The csharp-ls version installed by the app.
pub const CSHARP_LS_VERSION: &str = "0.20.0";
const MAX_SOLUTION_BYTES: u64 = 1024 * 1024;
const INSTALL_TIMEOUT: Duration = Duration::from_secs(120);
const SDK_TIMEOUT: Duration = Duration::from_secs(5);

/// The result of an install attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallResult {
    Ok,
    Failed(String),
}

fn names_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn ends_with_ci(name: &str, suffix: &str) -> bool {
    name.len() >= suffix.len()
        && name
            .get(name.len() - suffix.len()..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

/// The `.csproj` paths a solution file lists, the quoted values that end in `.csproj` on one line.
fn projects_in(solution_text: &str) -> Vec<String> {
    solution_text
        .split('"')
        .enumerate()
        .filter(|(index, _)| index % 2 == 1)
        .map(|(_, value)| value)
        .filter(|value| !value.contains(['\r', '\n']) && ends_with_ci(value, ".csproj"))
        .map(str::to_string)
        .collect()
}

fn safe_text(root: &Path, file: &Path) -> String {
    let Some(full) = real_path(file) else {
        return String::new();
    };
    if !contains_project_path(root, &full)
        || fs::metadata(&full)
            .map(|meta| meta.len() > MAX_SOLUTION_BYTES)
            .unwrap_or(true)
    {
        return String::new();
    }
    fs::read_to_string(&full).unwrap_or_default()
}

/// The solution for a C# file: the only solution in its folder or the nearest ancestor that holds one, or else the one that lists the nearest project.
/// Only folders inside the project's real root are searched.
pub fn find_solution(folder: &Path, file: &Path) -> Option<PathBuf> {
    let root = real_path(folder)?;
    let mut directory = real_path(file)?.parent()?.to_path_buf();
    let mut project: Option<PathBuf> = None;
    while contains_project_path(&root, &directory) {
        let entries = names_in(&directory);
        if project.is_none() {
            project = entries
                .iter()
                .find(|name| ends_with_ci(name, ".csproj"))
                .map(|name| directory.join(name));
        }
        let mut solutions = Vec::new();
        for name in entries.iter().filter(|name| ends_with_ci(name, ".sln")) {
            let candidate = directory.join(name);
            if real_path(&candidate).is_some_and(|actual| contains_project_path(&root, &actual)) {
                solutions.push(candidate);
            }
        }
        if solutions.len() == 1 {
            return solutions.pop();
        }
        for solution in &solutions {
            let text = safe_text(&root, solution);
            let listed = projects_in(&text)
                .iter()
                .map(|rel| normalize_lexically(&directory.join(rel.replace('\\', "/"))))
                .collect::<Vec<_>>();
            if let Some(nearest) = &project {
                let wanted = nearest.to_string_lossy().to_lowercase();
                if listed
                    .iter()
                    .any(|candidate| candidate.to_string_lossy().to_lowercase() == wanted)
                {
                    return Some(solution.clone());
                }
            }
        }
        if directory == root {
            break;
        }
        match directory.parent() {
            Some(parent) => directory = parent.to_path_buf(),
            None => break,
        }
    }
    None
}

/// The dotnet tool folder that csharp-ls installs into.
pub fn dotnet_tool_dir() -> Option<PathBuf> {
    home_dir().map(|home| home.join(".dotnet").join("tools"))
}

/// The dotnet command, found on PATH or in the dotnet tool folder.
pub fn find_dotnet() -> Option<PathBuf> {
    let extra: Vec<PathBuf> = dotnet_tool_dir().into_iter().collect();
    resolve_executable(
        if cfg!(windows) {
            "dotnet.exe"
        } else {
            "dotnet"
        },
        &extra,
    )
}

/// Whether `--list-sdks` output names at least one installed SDK (a line that starts with a version and a bracket).
pub fn has_sdk(output: &ToolOutput) -> bool {
    output.ok
        && output.stdout.lines().any(|line| {
            let mut parts = line.split_whitespace();
            let version = parts.next().unwrap_or_default();
            let numbers = version.split('.').collect::<Vec<_>>();
            numbers.len() == 3
                && numbers
                    .iter()
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
                && parts.next().is_some_and(|word| word.starts_with('['))
        })
}

/// Installs csharp-ls with the dotnet SDK. Needs an SDK; without one the install says so.
pub fn install_csharp_ls(dotnet: Option<&Path>) -> InstallResult {
    let Some(dotnet) = dotnet else {
        return InstallResult::Failed(
            "Install a dotnet SDK before installing csharp-ls.".to_string(),
        );
    };
    if !has_sdk(&run_tool(dotnet, &["--list-sdks"], SDK_TIMEOUT)) {
        return InstallResult::Failed(
            "Install a dotnet SDK before installing csharp-ls.".to_string(),
        );
    }
    let output = run_tool(
        dotnet,
        &[
            "tool",
            "install",
            "-g",
            "csharp-ls",
            "--version",
            CSHARP_LS_VERSION,
        ],
        INSTALL_TIMEOUT,
    );
    if output.ok {
        InstallResult::Ok
    } else {
        InstallResult::Failed(format!("Could not install csharp-ls: {}", output.error))
    }
}
