//! Interactive PowerShell shells receive completion markers from PSReadLine, not guessed input.

use dawsha_supervisor::shell_integration::integrated_args;

#[cfg(target_os = "macos")]
#[test]
fn zsh_command_does_not_get_interactive_integration() {
    let args = vec!["-lc".to_string(), "echo test".to_string()];
    assert!(
        dawsha_supervisor::shell_integration::integrated_launch("/bin/zsh", &args, "test")
            .unwrap()
            .is_none()
    );
}

#[test]
fn powershell_completion_includes_readline_command_and_skips_command_mode() {
    let args = integrated_args("pwsh.exe", &["-NoProfile".into()], "test-secret")
        .expect("interactive shell");
    assert_eq!(&args[..2], &["-NoProfile", "-NoLogo"]);
    let encoded = args.last().expect("encoded integration script");
    assert_eq!(
        args.get(args.len().saturating_sub(2)).map(String::as_str),
        Some("-EncodedCommand")
    );
    assert!(encoded.len() > 1000);
    assert!(integrated_args(
        "pwsh.exe",
        &["-Command".into(), "echo hi".into()],
        "test-secret"
    )
    .is_none());
    assert!(integrated_args("cmd.exe", &[], "test-secret").is_none());
}

#[test]
fn directory_event_folders_must_exist_and_are_normalized_for_windows() {
    let folder = std::env::temp_dir().join(format!("dawsha-folder-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("create private test folder");
    let shown = dawsha_supervisor::paths::existing_folder(&folder.to_string_lossy())
        .expect("existing folder is accepted");
    // The temporary folder may be given by its short name (`RUNNER~1`), so the places are compared.
    assert_eq!(
        std::fs::canonicalize(&shown).expect("shown folder"),
        std::fs::canonicalize(&folder).expect("test folder")
    );
    assert!(!shown.starts_with(r"\\?\"), "{shown}");
    assert!(!shown.ends_with('\\') || std::path::Path::new(&shown).file_name().is_none());
    assert!(
        dawsha_supervisor::paths::existing_folder("C:\\not-a-real-dawsha-folder-xyz").is_none()
    );
    std::fs::remove_dir_all(folder).expect("remove private test folder");
}

#[test]
fn bash_and_zsh_launches_get_secret_integrations_owned_by_the_session() {
    for shell in ["bash.exe", "zsh.exe"] {
        let integration = dawsha_supervisor::shell_integration::integrated_launch(
            shell,
            &["-l".into()],
            "test-shell-secret",
        )
        .expect("integration configured")
        .expect("recognized shell integration");
        let folder = integration
            .folder
            .as_ref()
            .expect("private script folder")
            .path()
            .to_path_buf();
        assert!(folder.is_dir());
        let script = std::fs::read_dir(&folder)
            .expect("integration files")
            .filter_map(Result::ok)
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            .collect::<String>();
        assert!(script.contains("test-shell-secret"));
        assert!(
            integration.args.iter().any(|arg| arg.contains("dawsha"))
                || shell.eq_ignore_ascii_case("zsh.exe")
        );
        drop(integration);
        assert!(!folder.exists());
    }
}
