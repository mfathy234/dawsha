//! Confined Files actions and the argument-list interface used to start external programs.

use dawsha_core::local_path::is_local;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

/// An external action available for a project file or folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    /// Open a file with its registered application.
    OpenDefault,
    /// Open a file in the running Visual Studio Code window.
    OpenVsCode {
        line: Option<usize>,
        column: Option<usize>,
    },
    /// Open an HTML file with the system browser.
    OpenBrowser,
    /// Show a file in the system file manager.
    Reveal,
    /// Open the project folder in the system file manager.
    QuickOpen,
    /// Open the project folder in Visual Studio Code.
    QuickOpenVsCode,
    /// Open a solution file with its registered application.
    QuickOpenVisualStudio,
}

/// Starts a program with separate arguments, allowing window tests to record requests safely.
pub trait ProgramLauncher: Send + Sync {
    /// Starts `program` with the supplied arguments without invoking a command shell.
    fn launch(&self, program: &str, args: &[String]) -> Result<(), String>;
}

/// The operating system process launcher used by the desktop window.
#[derive(Debug, Default)]
pub struct SystemProgramLauncher;

impl ProgramLauncher for SystemProgramLauncher {
    fn launch(&self, program: &str, args: &[String]) -> Result<(), String> {
        let executable = if cfg!(windows) && program.eq_ignore_ascii_case("code") {
            windows_code_executable().ok_or_else(|| {
                "Visual Studio Code could not be found. Install it or add it to PATH.".to_string()
            })?
        } else {
            program.to_string()
        };
        let mut command = Command::new(&executable);
        if cfg!(windows)
            && program.eq_ignore_ascii_case("explorer.exe")
            && args
                .first()
                .is_some_and(|argument| argument.starts_with("/select,"))
        {
            if let Some(path) = args
                .first()
                .and_then(|argument| argument.strip_prefix("/select,"))
            {
                #[cfg(windows)]
                if let Ok(raw) = explorer_select_raw_arg(path) {
                    command.raw_arg(raw);
                }
                #[cfg(not(windows))]
                let _ = path;
            }
            command.args(args.iter().skip(1));
        } else {
            command.args(args);
        }
        let child: Result<Child, std::io::Error> = command.spawn();
        child
            .map(|_| ())
            .map_err(|error| format!("Could not start {executable}: {error}"))
    }
}

/// Builds Explorer's raw select argument, quoting only the selected path.
pub fn explorer_select_raw_arg(path: &str) -> Result<String, String> {
    if path.contains('"') {
        return Err("Explorer cannot reveal a path that contains a quote.".to_string());
    }
    Ok(format!("/select,\"{path}\""))
}

fn windows_code_executable() -> Option<String> {
    let paths = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&paths) {
        let direct = directory.join("Code.exe");
        if direct.is_file() {
            return Some(direct.to_string_lossy().into_owned());
        }
        let shim = directory.join("code.cmd");
        if shim.is_file() {
            let installed = directory.join("..").join("Code.exe");
            if installed.is_file() {
                return Some(installed.to_string_lossy().into_owned());
            }
        }
    }
    ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|directory| {
            std::path::PathBuf::from(directory)
                .join("Microsoft VS Code")
                .join("Code.exe")
        })
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
}

/// Resolves and launches an action only when its target remains inside the canonical project root.
pub fn run_file_action(
    launcher: &dyn ProgramLauncher,
    root: &Path,
    relative: Option<&str>,
    action: &FileAction,
) -> Result<(), String> {
    // A network or device name is refused from its text, before any file call.
    let asked = relative.map_or_else(|| root.to_path_buf(), |path| root.join(path));
    if !is_local(root) || !is_local(&asked) {
        return Err("Only files on this computer can be opened.".to_string());
    }
    let root = root
        .canonicalize()
        .map_err(|_| "The project folder could not be found.".to_string())?;
    let full = match relative {
        Some(path) => {
            let full = root
                .join(path)
                .canonicalize()
                .map_err(|_| "The file could not be found.".to_string())?;
            if !full.starts_with(&root) || !full.is_file() {
                return Err("Choose a file inside this project.".to_string());
            }
            Some(full)
        }
        None => None,
    };
    if !is_local(&root) || full.as_deref().is_some_and(|path| !is_local(path)) {
        return Err("Only files on this computer can be opened.".to_string());
    }
    let root = crate::path_utils::plain_path(&root);
    let full = full.map(|path| crate::path_utils::plain_path(&path));
    let (program, args) = request(&root, full.as_deref(), action)?;
    match launcher.launch(&program, &args) {
        Ok(()) => Ok(()),
        Err(error)
            if full.is_some()
                && matches!(action, FileAction::OpenDefault | FileAction::OpenBrowser) =>
        {
            let Some(full) = full.as_deref() else {
                return Err(error);
            };
            let reveal = request(&root, Some(full), &FileAction::Reveal)?;
            match launcher.launch(&reveal.0, &reveal.1) {
                Ok(()) => Err(format!(
                    "Could not open this file: {error}. The file was revealed in {}.",
                    crate::system_words::on("Explorer", "Finder")
                )),
                Err(reveal_error) => Err(format!(
                    "Could not open this file: {error}. Could not reveal it: {reveal_error}"
                )),
            }
        }
        Err(error) => Err(error),
    }
}

fn request(
    root: &Path,
    full: Option<&Path>,
    action: &FileAction,
) -> Result<(String, Vec<String>), String> {
    let root_string = root.to_string_lossy().into_owned();
    let Some(full) = full else {
        if !matches!(
            action,
            FileAction::QuickOpen | FileAction::QuickOpenVsCode | FileAction::QuickOpenVisualStudio
        ) {
            return Err("Choose a file first.".to_string());
        }
        return match action {
            FileAction::QuickOpen => Ok((file_manager(), vec![root_string])),
            FileAction::QuickOpenVsCode => Ok((
                "code".to_string(),
                vec!["--reuse-window".into(), root_string],
            )),
            FileAction::QuickOpenVisualStudio => {
                let solution = std::fs::read_dir(root).ok().and_then(|entries| {
                    entries.filter_map(Result::ok).find(|entry| {
                        entry.file_type().is_ok_and(|kind| kind.is_file())
                            && entry
                                .path()
                                .extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| {
                                    ext.eq_ignore_ascii_case("sln")
                                        || ext.eq_ignore_ascii_case("slnx")
                                })
                    })
                });
                solution.map_or_else(
                    || Err("No Visual Studio solution was found in this folder.".to_string()),
                    |entry| {
                        Ok((
                            file_manager(),
                            vec![entry.path().to_string_lossy().into_owned()],
                        ))
                    },
                )
            }
            _ => Err("Choose a file first.".to_string()),
        };
    };
    let path = full.to_string_lossy().into_owned();
    match action {
        FileAction::OpenDefault if safe_to_open(full) => Ok((file_manager(), vec![path])),
        FileAction::OpenDefault | FileAction::Reveal => Ok((file_manager(), reveal_args(full)?)),
        FileAction::OpenVsCode { line, column } => {
            let target = match (
                line.filter(|value| *value > 0),
                column.filter(|value| *value > 0),
            ) {
                (Some(line), Some(column)) => format!("{path}:{line}:{column}"),
                (Some(line), None) => format!("{path}:{line}"),
                _ => path,
            };
            Ok((
                "code".to_string(),
                vec!["--reuse-window".into(), "-g".into(), target],
            ))
        }
        FileAction::OpenBrowser if is_html(full) => Ok((file_manager(), vec![path])),
        FileAction::OpenBrowser => Err("Choose an HTML file to open in the browser.".to_string()),
        FileAction::QuickOpen | FileAction::QuickOpenVsCode | FileAction::QuickOpenVisualStudio => {
            Err("Choose a project folder to open.".to_string())
        }
    }
}

fn file_manager() -> String {
    if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
    .to_string()
}

fn reveal_args(path: &Path) -> Result<Vec<String>, String> {
    if cfg!(windows) {
        let path = path.to_string_lossy();
        if path.contains('"') {
            return Err("Explorer cannot reveal a path that contains a quote.".to_string());
        }
        Ok(vec![format!("/select,{path}")])
    } else if cfg!(target_os = "macos") {
        Ok(vec!["-R".into(), path.to_string_lossy().into_owned()])
    } else {
        Ok(vec![path
            .parent()
            .map_or_else(|| path.to_path_buf(), Path::to_path_buf)
            .to_string_lossy()
            .into_owned()])
    }
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
}

fn is_html(path: &Path) -> bool {
    matches!(extension(path).as_deref(), Some("html" | "htm"))
}

fn safe_to_open(path: &Path) -> bool {
    matches!(
        extension(path).as_deref(),
        Some(
            "txt"
                | "md"
                | "markdown"
                | "json"
                | "jsonc"
                | "json5"
                | "yml"
                | "yaml"
                | "toml"
                | "ini"
                | "cfg"
                | "conf"
                | "xml"
                | "csv"
                | "tsv"
                | "log"
                | "env"
                | "lock"
                | "diff"
                | "patch"
                | "ts"
                | "tsx"
                | "jsx"
                | "css"
                | "scss"
                | "sass"
                | "less"
                | "mts"
                | "cts"
                | "html"
                | "htm"
                | "svg"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "bmp"
                | "ico"
                | "pdf"
                | "rs"
                | "go"
                | "cs"
                | "csproj"
                | "sln"
                | "java"
                | "kt"
                | "swift"
                | "c"
                | "h"
                | "cc"
                | "cpp"
                | "hpp"
                | "sql"
                | "graphql"
                | "proto"
                | "vue"
                | "svelte"
                | "astro"
                | "razor"
                | "cshtml"
                | "gradle"
        )
    )
}
