//! Confined and shell-quoted file paths dropped into a terminal or chat composer.

use std::path::Path;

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
    let path = full.to_string_lossy();
    let quoted = if shell_pane {
        quote_shell(&path, syntax)
    } else if path.chars().any(char::is_whitespace) {
        format!("\"{path}\"")
    } else {
        path.into_owned()
    };
    Ok(format!("{quoted} "))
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
