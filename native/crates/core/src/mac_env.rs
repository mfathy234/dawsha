//! Environment setup for macOS app bundles.

use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// PATH as the login shell told it, before the folders added here.
static TERMINAL_PATH: OnceLock<String> = OnceLock::new();

/// The PATH a new terminal has. The process's own PATH can hold folders that the person's shell does not search.
pub fn terminal_path() -> String {
    TERMINAL_PATH
        .get()
        .cloned()
        .unwrap_or_else(|| std::env::var("PATH").unwrap_or_default())
}

fn parse_path(output: &str) -> Option<&str> {
    let (_, rest) = output.split_once("__DAWSHA_PATH_START__\n")?;
    let (path, _) = rest.split_once("\n__DAWSHA_PATH_END__")?;
    Some(path)
}

fn merge_path(shell: Option<&str>, existing: &str, home: Option<&str>) -> String {
    let local = home.map(|home| format!("{home}/.local/bin"));
    let mut paths = Vec::new();
    for path in shell
        .unwrap_or("")
        .split(':')
        .chain(existing.split(':'))
        .chain(
            [
                Some("/opt/homebrew/bin"),
                Some("/usr/local/bin"),
                local.as_deref(),
            ]
            .into_iter()
            .flatten(),
        )
    {
        if path.starts_with('/') && !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths.join(":")
}

/// Sets paths that the shared code expects on macOS.
pub fn init(desktop: bool) {
    let home = std::env::var("HOME").ok().filter(|value| !value.is_empty());
    if let Some(home) = home.as_deref() {
        for (name, value) in [
            ("USERPROFILE", home.to_string()),
            ("APPDATA", format!("{home}/Library/Application Support")),
            (
                "LOCALAPPDATA",
                format!("{home}/Library/Application Support"),
            ),
        ] {
            if std::env::var_os(name).is_none_or(|value| value.is_empty()) {
                std::env::set_var(name, value);
            }
        }
    }
    if !desktop {
        return;
    }
    // An app opened from Finder has no locale, and shells would then treat text as plain bytes.
    if ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .all(|name| std::env::var_os(name).is_none_or(|value| value.is_empty()))
    {
        std::env::set_var("LANG", "en_US.UTF-8");
    }
    if std::env::var_os("TERM").is_some() {
        return;
    }
    let existing = std::env::var("PATH").unwrap_or_default();
    let shell = std::env::var_os("SHELL")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/bin/zsh".into());
    let output = Command::new(shell)
        .args([
            "-ilc",
            "printf '__DAWSHA_PATH_START__\\n%s\\n__DAWSHA_PATH_END__\\n' \"$PATH\"",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()
        .and_then(|mut child| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => return child.wait_with_output().ok(),
                    Ok(Some(_)) | Err(_) => return None,
                    Ok(None) if Instant::now() >= deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return None;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
    let output = output
        .as_ref()
        .and_then(|value| std::str::from_utf8(&value.stdout).ok());
    let shell = output.and_then(parse_path);
    let _ = TERMINAL_PATH.set(shell.unwrap_or(&existing).to_string());
    std::env::set_var("PATH", merge_path(shell, &existing, home.as_deref()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_only_marked_path() {
        assert_eq!(
            parse_path("noise\n__DAWSHA_PATH_START__\n/a:/b\n__DAWSHA_PATH_END__\n"),
            Some("/a:/b")
        );
        assert_eq!(parse_path("noise /a:/b"), None);
    }

    #[test]
    fn merges_absolute_paths_in_order() {
        assert_eq!(
            merge_path(Some("/a:relative:/b"), "/b:/c::.", Some("/home/me")),
            "/a:/b:/c:/opt/homebrew/bin:/usr/local/bin:/home/me/.local/bin"
        );
    }
}
