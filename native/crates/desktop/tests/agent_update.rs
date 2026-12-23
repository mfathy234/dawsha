use std::path::PathBuf;

use dawsha_desktop::agent_update::plan;
use dawsha_desktop::agent_versions::VersionRow;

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
