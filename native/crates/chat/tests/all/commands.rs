use dawsha_chat::commands::{list_with_skills, Command};
use std::{fs, path::PathBuf};

fn temp() -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-commands-{}", crate::support::unique()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn builtins_precede_project_user_and_skills_in_dawsha_1_order() {
    let root = temp();
    fs::create_dir_all(root.join("project/.claude/commands")).unwrap();
    fs::create_dir_all(root.join("user/commands")).unwrap();
    fs::write(root.join("project/.claude/commands/ship.md"), "Ship this").unwrap();
    fs::write(root.join("user/commands/review.md"), "Review this").unwrap();
    let skill = Command {
        name: "arabic-skill".into(),
        description: "مساعدة".into(),
        scope: "skill".into(),
    };
    let rows = list_with_skills(
        "claude",
        &root.join("project"),
        &root.join("user"),
        &[skill],
    );
    assert_eq!(rows[0].name, "/help");
    assert_eq!(rows[16].name, "ship");
    assert_eq!(rows[17].name, "review");
    assert_eq!(rows[18].name, "arabic-skill");
}
