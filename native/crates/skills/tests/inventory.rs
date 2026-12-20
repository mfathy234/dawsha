//! Integration tests for skill inventory, search, export, and install state.

use dawsha_skills::{
    export_skill, filter_skills, install_skill, list_skills, remove_installed_skill, resolve_skill,
    skill_id_for_path, SkillHomes, SkillLocations, SkillQuery,
};
use std::fs;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("dawsha-skills-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).expect("create isolated test folder");
    p
}
fn locations(root: &std::path::Path) -> SkillLocations {
    SkillLocations {
        claude: root.join(".claude"),
        codex: root.join(".codex"),
        shared: root.join(".agents"),
        projects: vec![],
    }
}

#[test]
fn lists_parses_arabic_searches_resolves_and_exports() {
    let root = temp("arabic");
    let l = locations(&root);
    let skill = l.claude.join("skills/مراجعة");
    fs::create_dir_all(&skill).expect("skill dir");
    fs::write(
        skill.join("SKILL.md"),
        "---\nname: test\ndescription: مراجعة الشيفرة\n---\n# عنوان",
    )
    .expect("skill file");
    let items = list_skills(&l);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].description.as_deref(), Some("مراجعة الشيفرة"));
    assert_eq!(
        resolve_skill(&l, &items[0].id).map(|e| e.name),
        Some("مراجعة".into())
    );
    let q = SkillQuery {
        kind: "skill".into(),
        agent: "claude".into(),
        query: "مراجعة".into(),
    };
    assert_eq!(filter_skills(&items, &q).len(), 1);
    let out = root.join("out");
    fs::create_dir(&out).expect("output dir");
    let copied = export_skill(&l, &items[0].id, &out).expect("export");
    assert!(copied.join("SKILL.md").is_file());
    assert!(export_skill(&l, &items[0].id, &out).is_err());
}

#[test]
fn missing_roots_and_invalid_ids_are_empty() {
    let root = temp("missing");
    let l = locations(&root);
    assert!(list_skills(&l).is_empty());
    assert!(resolve_skill(&l, "arbitrary").is_none());
}

#[test]
fn skill_id_matches_electron_sha256_formula() {
    let expected = "41d8dc4e26c411991e79685a";
    assert_eq!(
        skill_id_for_path("C:\\Users\\Dawsha\\skills\\مراجعة"),
        expected
    );
}

#[test]
fn discovers_skill_in_nested_plugin_cache() {
    let root = temp("plugin");
    let l = locations(&root);
    let skill = l
        .claude
        .join("plugins/cache/vendor/plugin/1.0/skills/review");
    fs::create_dir_all(&skill).expect("plugin skill dir");
    fs::write(skill.join("SKILL.md"), "Review carefully").expect("skill file");
    let items = list_skills(&l);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "review");
    assert_eq!(items[0].agent, "claude");
}

#[test]
fn export_rejects_skill_more_than_eight_levels_deep() {
    let root = temp("deep-export");
    let l = locations(&root);
    let skill = l.claude.join("skills/deep");
    let mut nested = skill.clone();
    for index in 0..9 {
        nested.push(format!("level-{index}"));
    }
    fs::create_dir_all(&nested).expect("nested dir");
    fs::write(skill.join("SKILL.md"), "skill").expect("skill file");
    let out = root.join("out");
    fs::create_dir(&out).expect("output dir");
    let item = list_skills(&l).remove(0);
    assert_eq!(
        export_skill(&l, &item.id, &out).unwrap_err(),
        "Skill is too deeply nested."
    );
}

#[test]
fn export_rejects_skill_with_more_than_two_thousand_files() {
    let root = temp("many-export");
    let l = locations(&root);
    let skill = l.claude.join("skills/many");
    fs::create_dir_all(&skill).expect("skill dir");
    fs::write(skill.join("SKILL.md"), "skill").expect("skill file");
    for index in 0..2000 {
        fs::write(skill.join(format!("file-{index}")), "data").expect("file");
    }
    let out = root.join("out");
    fs::create_dir(&out).expect("output dir");
    let item = list_skills(&l).remove(0);
    assert_eq!(
        export_skill(&l, &item.id, &out).unwrap_err(),
        "Skill has too many files."
    );
}

#[test]
fn install_status_and_remove_follow_agent_selection() {
    let root = temp("install");
    let h = SkillHomes {
        claude: root.join(".claude"),
        codex: root.join(".codex"),
    };
    let installed = install_skill(&h, &["claude"]);
    assert!(installed.ok);
    assert_eq!(
        installed.status.expect("status").claude,
        dawsha_skills::InstallState::Installed
    );
    assert_eq!(
        dawsha_skills::skill_status(&h).codex,
        dawsha_skills::InstallState::Missing
    );
    let removed = remove_installed_skill(&h, &["claude"]);
    assert!(removed.ok);
    assert_eq!(
        dawsha_skills::skill_status(&h).claude,
        dawsha_skills::InstallState::Missing
    );
}
