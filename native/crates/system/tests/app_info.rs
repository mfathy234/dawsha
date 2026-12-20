//! App information, derived from the Electron app info handler, the PTY manager's info, and the launch command helpers.
mod common;

use dawsha_system::{app_info, claude_command, codex_command, shell_command, AppInfoInput, Env};
use std::path::PathBuf;

fn env(pairs: &[(&str, &str)]) -> Env {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn input<'a>(platform: &'a str, env: &'a Env) -> AppInfoInput<'a> {
    AppInfoInput {
        platform,
        env,
        home: PathBuf::from(r"C:\Users\me"),
        user_data: PathBuf::from(r"C:\Users\me\AppData\Roaming\Dawsha"),
        build_version: "1.16.5",
    }
}

#[test]
fn claude_command_is_an_override_or_the_platform_default() {
    assert_eq!(claude_command("win32", &env(&[])), "claude.exe");
    assert_eq!(claude_command("linux", &env(&[])), "claude");
    assert_eq!(
        claude_command(
            "win32",
            &env(&[("DAWSHA_CLAUDE_COMMAND", "C:\\tools\\claude.cmd")])
        ),
        "C:\\tools\\claude.cmd"
    );
    assert_eq!(
        claude_command("win32", &env(&[("DAWSHA_CLAUDE_COMMAND", "")])),
        "claude.exe"
    );
}

#[test]
fn codex_command_is_an_override_or_codex() {
    assert_eq!(codex_command(&env(&[])), "codex");
    assert_eq!(
        codex_command(&env(&[("DAWSHA_CODEX_COMMAND", "codex-dev")])),
        "codex-dev"
    );
}

#[test]
fn shell_command_follows_the_override_then_the_platform() {
    assert_eq!(
        shell_command("win32", &env(&[("DAWSHA_SHELL", "bash.exe")])),
        "bash.exe"
    );
    assert_eq!(shell_command("darwin", &env(&[])), "/bin/zsh");
    assert_eq!(
        shell_command("darwin", &env(&[("SHELL", "/bin/fish")])),
        "/bin/fish"
    );
    assert_eq!(shell_command("linux", &env(&[])), "/bin/bash");
    assert_eq!(
        shell_command("linux", &env(&[("SHELL", "/usr/bin/zsh")])),
        "/usr/bin/zsh"
    );
}

#[test]
fn windows_prefers_pwsh_when_it_is_on_path_and_falls_back_to_windows_powershell() {
    let folder = common::temp_folder("shell-path");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("create folder");
    let folder_text = folder.to_string_lossy().to_string();
    let without = env(&[("PATH", &format!(r"C:\nowhere;{folder_text}"))]);
    assert_eq!(shell_command("win32", &without), "powershell.exe");
    std::fs::write(folder.join("pwsh.exe"), b"").expect("write fake pwsh");
    assert_eq!(shell_command("win32", &without), "pwsh.exe");
    assert_eq!(shell_command("win32", &env(&[])), "powershell.exe");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn version_comes_from_the_environment_override_or_the_build() {
    let plain = env(&[]);
    assert_eq!(app_info(&input("win32", &plain)).version, "1.16.5");
    let overridden = env(&[("DAWSHA_APP_VERSION", "9.9.9")]);
    assert_eq!(app_info(&input("win32", &overridden)).version, "9.9.9");
    let empty = env(&[("DAWSHA_APP_VERSION", "")]);
    assert_eq!(app_info(&input("win32", &empty)).version, "1.16.5");
}

#[test]
fn home_on_start_is_only_reported_when_the_environment_turns_it_off() {
    let plain = env(&[]);
    assert_eq!(app_info(&input("win32", &plain)).home_on_start, None);
    let off = env(&[("DAWSHA_HOME_ON_START", "0")]);
    assert_eq!(app_info(&input("win32", &off)).home_on_start, Some(false));
    let on = env(&[("DAWSHA_HOME_ON_START", "1")]);
    assert_eq!(app_info(&input("win32", &on)).home_on_start, None);
}

#[test]
fn fills_every_field_from_the_platform_folders_and_build() {
    let plain = env(&[]);
    let info = app_info(&input("win32", &plain));
    assert_eq!(info.claude_command, "claude.exe");
    assert_eq!(info.codex_command, "codex");
    assert_eq!(info.home, PathBuf::from(r"C:\Users\me"));
    assert_eq!(
        info.user_data,
        PathBuf::from(r"C:\Users\me\AppData\Roaming\Dawsha")
    );
}
