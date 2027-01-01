//! Agent version check messages update the isolated Settings window.

use dawsha_desktop::agent_versions::{
    parse_version, resolve_executable, run_path, run_path_within,
};
use std::fs;
use std::time::Duration;

#[cfg(unix)]
#[test]
fn unix_symlink_to_shebang_script_reports_version() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let folder =
        std::env::temp_dir().join(format!("dawsha-version-symlink-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let script = folder.join("codex.js");
    fs::write(&script, "#!/bin/sh\necho 4.5.6\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let link = folder.join("codex");
    symlink(&script, &link).unwrap();
    assert_eq!(
        resolve_executable(link.to_str().unwrap()),
        Some(link.clone())
    );
    assert_eq!(
        run_path(&link, &["--version"])
            .as_deref()
            .and_then(parse_version),
        Some("4.5.6".into())
    );
    fs::remove_dir_all(folder).unwrap();
}

#[cfg(windows)]
fn spaced_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("dawsha agent {name} {}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("create isolated test folder");
    folder
}

#[cfg(windows)]
#[test]
fn a_cmd_file_in_a_folder_with_a_space_prints_its_version() {
    let folder = spaced_folder("run");
    let tool = folder.join("tool.cmd");
    fs::write(&tool, "@echo off\r\necho tool 4.5.6 %1\r\n").expect("write harmless script");
    // npm also leaves a shell script without an extension beside the .cmd file.
    fs::write(folder.join("tool"), "#!/bin/sh\n").expect("write shell script");

    let out = run_path(&tool, &["--version"]);
    assert_eq!(out.as_deref().and_then(parse_version), Some("4.5.6".into()));
    let found = resolve_executable(folder.join("tool").to_str().expect("path"));
    assert_eq!(found, Some(tool));
    assert_eq!(run_path(&folder.join("a%PATH%.cmd"), &["--version"]), None);
    let _ = fs::remove_dir_all(folder);
}

#[cfg(windows)]
#[test]
fn a_call_that_takes_too_long_ends_everything_it_started() {
    let folder = spaced_folder("slow");
    let tool = folder.join("slow.cmd");
    fs::write(
        &tool,
        "@echo off\r\ncd /d \"%~dp0\"\r\npowershell -NoProfile -Command \"Start-Sleep -Seconds 5; Set-Content marker.txt late\"\r\n",
    )
    .expect("write harmless script");

    let out = run_path_within(&tool, &["--version"], Duration::from_secs(2));
    assert_eq!(out, None);
    std::thread::sleep(Duration::from_secs(7));
    assert!(
        !folder.join("marker.txt").exists(),
        "a child outlived the call"
    );
    let _ = fs::remove_dir_all(folder);
}

/// Whether a program whose command line ends in `text` runs.
#[cfg(target_os = "macos")]
fn runs(text: &str) -> bool {
    let listed = std::process::Command::new("/bin/ps")
        .args(["-xww", "-o", "command="])
        .output()
        .expect("list processes");
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .any(|line| line.ends_with(text))
}

#[cfg(target_os = "macos")]
#[test]
fn a_call_that_takes_too_long_ends_everything_it_started() {
    let nap = format!("sleep 61.{}", std::process::id());
    let script = format!("{nap} & {nap}; :");
    let call = std::thread::spawn(move || {
        run_path_within(
            std::path::Path::new("/bin/sh"),
            &["-c", &script],
            Duration::from_secs(1),
        )
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(runs(&nap));
    assert_eq!(call.join().expect("the call returns"), None);
    assert!(!runs(&nap), "a child outlived the call");
}
