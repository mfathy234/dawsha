//! Explorer selection arguments and window entry points.

use dawsha_desktop::explorer::select_argument;

#[test]
fn explorer_select_keeps_a_spaced_path_inside_its_option() {
    assert_eq!(
        select_argument(r"C:\work folder\handover.md"),
        r#"/select,"C:\work folder\handover.md""#
    );
}

#[cfg(windows)]
#[test]
fn explorer_success_does_not_depend_on_its_exit_code() {
    use dawsha_desktop::explorer::start_command;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let mut command = Command::new("cmd.exe");
    command
        .creation_flags(0x0800_0000)
        .args(["/c", "exit", "1"]);
    assert!(start_command(command).is_ok());
}

#[cfg(windows)]
#[test]
fn raw_cmd_line_preserves_a_spaced_script_path() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let folder = std::env::temp_dir().join(format!("dawsha cmd {}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder should be created");
    let script = folder.join("capture arg.cmd");
    let output = folder.join("captured value.txt");
    std::fs::write(
        &script,
        format!("@echo off\r\necho %~1> \"{}\"\r\n", output.display()),
    )
    .expect("test script should be written");
    let line = format!("/d /c \"\"{}\" \"value with spaces\"\"", script.display());
    let mut command = Command::new(std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()));
    command.creation_flags(0x0800_0000).raw_arg(line);
    let status = command.status().expect("cmd should start");
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(output)
            .expect("output should exist")
            .trim(),
        "value with spaces"
    );
}
