use std::path::PathBuf;

use dawsha_desktop::agent_update::plan;
use dawsha_desktop::agent_versions::VersionRow;

#[cfg(target_os = "macos")]
#[test]
fn mac_installer_uses_the_native_script() {
    let plan = dawsha_desktop::agent_update::install_plan("Claude Code", false).unwrap();
    assert!(plan
        .args
        .iter()
        .any(|word| word == "curl -fsSL https://claude.ai/install.sh | bash"));
    assert!(!plan.args.iter().any(|word| word == "powershell"));
}

#[cfg(target_os = "macos")]
#[test]
fn mac_prefix_rejects_shell_syntax() {
    let rows = [VersionRow {
        name: "Claude Code",
        installed: None,
        latest: None,
        update_available: true,
    }];
    assert!(plan(&rows, &[PathBuf::from("/tmp/unsafe;command")], true).is_err());
    let safe = plan(&rows, &[PathBuf::from("/tmp/safe folder")], true)
        .unwrap()
        .unwrap();
    assert!(safe.args.iter().any(|word| word == "'/tmp/safe folder'"));
}

#[cfg(target_os = "macos")]
#[test]
fn mac_npm_claude_symlink_uses_npm_update() {
    use std::os::unix::fs::symlink;
    let folder = std::env::temp_dir().join(format!("dawsha-update-{}", std::process::id()));
    let target = folder.join("node_modules/claude.js");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, "#!/bin/sh\n").unwrap();
    symlink(&target, folder.join("claude")).unwrap();
    let rows = [VersionRow {
        name: "Claude Code",
        installed: None,
        latest: None,
        update_available: true,
    }];
    let result = plan(&rows, std::slice::from_ref(&folder), true)
        .unwrap()
        .unwrap();
    assert!(result.args.iter().any(|word| word == "npm"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn two_claude_installs_are_never_updated() {
    let rows = [VersionRow {
        name: "Claude Code",
        installed: Some("1.0.0".into()),
        latest: Some("2.0.0".into()),
        update_available: true,
    }];
    let folders = [PathBuf::from(r"C:\one"), PathBuf::from(r"C:\two")];
    assert!(plan(&rows, &folders, true).is_err());
}
