//! Interactive PowerShell shells receive completion markers from PSReadLine, not guessed input.

use dawsha_supervisor::shell_integration::integrated_args;

#[test]
fn powershell_completion_includes_readline_command_and_skips_command_mode() {
    let args = integrated_args("pwsh.exe", &["-NoProfile".into()]).expect("interactive shell");
    assert_eq!(&args[..2], &["-NoProfile", "-NoLogo"]);
    let encoded = args.last().expect("encoded integration script");
    assert_eq!(
        args.get(args.len().saturating_sub(2)).map(String::as_str),
        Some("-EncodedCommand")
    );
    assert!(encoded.len() > 1000);
    assert!(integrated_args("pwsh.exe", &["-Command".into(), "echo hi".into()]).is_none());
    assert!(integrated_args("cmd.exe", &[]).is_none());
}
