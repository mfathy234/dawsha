//! App information, derived from the Electron app info handler, the PTY manager's info, and the launch command helpers.
use dawsha_system::{shell_command, Env};

fn env(pairs: &[(&str, &str)]) -> Env {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn windows_prefers_pwsh_when_it_is_on_path_and_falls_back_to_windows_powershell() {
    let folder = crate::common::temp_folder("shell-path");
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
