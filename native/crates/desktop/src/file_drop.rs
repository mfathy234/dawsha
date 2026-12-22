//! Confined and shell-quoted file paths dropped into a terminal or chat composer.

use std::path::{Path, PathBuf};

/// The command syntax used to quote a dropped path for a shell pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellSyntax {
    /// PowerShell single-quoted strings, where apostrophes double.
    PowerShell,
    /// Command Prompt double-quoted arguments.
    Cmd,
    /// POSIX single-quoted shell arguments.
    Posix,
}

/// Resolves a dropped file inside its project and returns its quoted path plus one trailing space.
pub fn path_for_file(
    root: &Path,
    candidate: &Path,
    shell_pane: bool,
    syntax: ShellSyntax,
) -> Result<String, String> {
    let root = root
        .canonicalize()
        .map_err(|_| "The project folder could not be found.".to_string())?;
    let full = candidate
        .canonicalize()
        .map_err(|_| "The dropped file could not be found.".to_string())?;
    if !full.starts_with(&root) || !full.is_file() {
        return Err("Choose a file inside this project.".to_string());
    }
    let plain = crate::path_utils::plain_path(&full);
    let path = plain.to_string_lossy();
    let quoted = if shell_pane {
        quote_shell(&path, syntax)
    } else if path.chars().any(char::is_whitespace) {
        format!("\"{path}\"")
    } else {
        path.into_owned()
    };
    Ok(format!("{quoted} "))
}

/// Builds one clipboard-style paste string for a native drop gesture.
pub fn drop_paste_text(
    paths: &[PathBuf],
    shell_pane: bool,
    syntax: ShellSyntax,
) -> Result<String, String> {
    let mut resolved = Vec::new();
    for path in paths.iter().take(20) {
        if path.as_os_str().is_empty() {
            continue;
        }
        let full = path
            .canonicalize()
            .map_err(|_| "The dropped path could not be found.".to_string())?;
        let kind = std::fs::metadata(&full)
            .map_err(|_| "The dropped path could not be read.".to_string())?;
        if !kind.is_file() && !kind.is_dir() {
            return Err("Choose a file or folder to drop.".to_string());
        }
        resolved.push(
            crate::path_utils::plain_path(&full)
                .to_string_lossy()
                .into_owned(),
        );
    }
    Ok(drop_paste_text_for_paths(&resolved, shell_pane, syntax))
}

/// Quotes path text using the paste rules used for one Electron drop gesture.
pub fn drop_paste_text_for_paths(
    paths: &[String],
    shell_pane: bool,
    syntax: ShellSyntax,
) -> String {
    let mut text = String::new();
    for path in paths.iter().filter(|path| !path.is_empty()).take(20) {
        let quoted = if shell_pane {
            quote_shell(path, syntax)
        } else if path.chars().any(char::is_whitespace) {
            format!("\"{path}\"")
        } else {
            path.clone()
        };
        text.push_str(&quoted);
        text.push(' ');
    }
    text
}

/// Quotes a path with the shell rules used by the Electron renderer.
pub fn quote_shell(path: &str, syntax: ShellSyntax) -> String {
    let plain = path
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "_-.:\\/".contains(character));
    if plain {
        return path.to_string();
    }
    match syntax {
        ShellSyntax::Cmd => format!("\"{path}\""),
        ShellSyntax::PowerShell => format!("'{}'", path.replace('\'', "''")),
        ShellSyntax::Posix => format!("'{}'", path.replace('\'', "'\\''")),
    }
}
