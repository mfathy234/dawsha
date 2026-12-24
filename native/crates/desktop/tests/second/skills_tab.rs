use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::services::Locations;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::skills_service::{
    change_dawsha_skill, export_one, load_skills, skill_open_path, SkillExport, SkillOp,
    SkillsLocations,
};
use dawsha_skills::{InstallState, SkillHomes, SkillLocations, SkillStatus};
use std::path::{Path, PathBuf};

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app.locations = Locations::default();
    app
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-desktop-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    dir
}

fn skills_at(root: &Path) -> SkillsLocations {
    SkillsLocations {
        locations: SkillLocations {
            claude: root.join("claude"),
            codex: root.join("codex"),
            shared: root.join("shared"),
            projects: Vec::new(),
        },
        homes: SkillHomes {
            claude: root.join("claude"),
            codex: root.join("codex"),
        },
    }
}

fn unknown_status() -> SkillStatus {
    SkillStatus {
        claude: InstallState::Missing,
        codex: InstallState::Missing,
    }
}

#[test]
fn open_and_export_skill_messages_are_reachable_and_confined_to_the_fake_inventory() {
    let root = scratch("open-export");
    let locations = skills_at(&root);
    let skill_folder = locations.locations.claude.join("skills").join("sample");
    std::fs::create_dir_all(&skill_folder).expect("create fake skill folder");
    std::fs::write(skill_folder.join("SKILL.md"), "# Sample skill\n")
        .expect("write fake skill file");
    let scanned = load_skills(Some(&locations), &[]).expect("scan isolated skills");
    let skill = scanned
        .entries
        .iter()
        .find(|entry| entry.name == "sample")
        .expect("find fake skill");
    let skill_id = skill.id.clone();
    let opened = skill_open_path(Some(&locations), &skill_id, &[]).expect("resolve fake skill");
    assert_eq!(
        opened,
        std::fs::canonicalize(skill_folder.join("SKILL.md")).expect("canonical file")
    );
    let export_folder = root.join("exports");
    std::fs::create_dir_all(&export_folder).expect("create fake export folder");
    let exported = export_one(Some(&locations), &skill_id, &export_folder, &[])
        .expect("export the fake skill");
    assert_eq!(
        std::fs::read_to_string(exported.join("SKILL.md")).expect("read exported skill"),
        "# Sample skill\n"
    );

    let mut app = window();
    app.panel.open = true;
    app.panel.tab = PanelTab::Skills;
    app.locations.skills = Some(locations);
    app.panel.skills.entries = Some(scanned.entries);
    app.panel.skills.status = Some(scanned.status);
    let _ = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    let _ = update(&mut app, Msg::OpenSkill(skill_id));
    assert!(app.panel.skills.busy);
    let _ = update(&mut app, Msg::SkillOpened(Ok(())));
    assert_eq!(
        app.panel.skills.message.as_deref(),
        Some("Opened skill file.")
    );

    let exported = root.join("exported-SKILL.md");
    std::fs::write(&exported, "# Exported\n").expect("write fake export result");
    let _ = update(
        &mut app,
        Msg::SkillsExported(Ok(Some(SkillExport::One(exported.clone())))),
    );
    assert!(app
        .panel
        .skills
        .message
        .as_deref()
        .is_some_and(|message| message.contains("exported-SKILL.md")));
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn asking_to_remove_the_dawsha_skill_waits_for_confirmation() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Skills));
    let _ = update(&mut app, Msg::SkillsLoaded(Err("stop".into())));
    let _ = update(&mut app, Msg::AskRemoveSkill);
    assert!(app.panel.skills.confirm_remove);
    let _ = update(&mut app, Msg::CancelRemoveSkill);
    assert!(!app.panel.skills.confirm_remove);
    let _ = update(&mut app, Msg::ConfirmRemoveSkill);
    assert!(!app.panel.skills.busy, "confirming nothing removes nothing");
}

#[test]
fn a_confirmed_removal_runs_once_and_closes_the_question() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Skills));
    let _ = update(&mut app, Msg::SkillsLoaded(Err("stop".into())));
    let _ = update(&mut app, Msg::AskRemoveSkill);
    let _ = update(&mut app, Msg::ConfirmRemoveSkill);
    assert!(!app.panel.skills.confirm_remove);
    assert!(app.panel.skills.busy);
}

#[test]
fn the_dawsha_skill_installs_into_temp_homes_and_removes_again() {
    let root = scratch("skill-install");
    let locations = skills_at(&root);
    let installed = change_dawsha_skill(Some(&locations), &SkillOp::Install, &[]).expect("install");
    let status = installed.status;
    assert_eq!(status.claude, InstallState::Installed);
    assert_eq!(status.codex, InstallState::Installed);
    let removed = change_dawsha_skill(Some(&locations), &SkillOp::Remove, &[]).expect("remove");
    assert_eq!(removed.status.claude, InstallState::Missing);
    assert_eq!(removed.status.codex, InstallState::Missing);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scan_reads_user_skills_from_temp_folders_with_their_descriptions() {
    let root = scratch("skill-scan");
    let folder = root.join("shared").join("skills").join("alpha");
    std::fs::create_dir_all(&folder).expect("skill folder");
    std::fs::write(
        folder.join("SKILL.md"),
        "---\ndescription: Checks the alpha thing\n---\n# Alpha\n",
    )
    .expect("skill file");
    let update = load_skills(Some(&skills_at(&root)), &[]).expect("scan");
    let alpha = update
        .entries
        .iter()
        .find(|entry| entry.name == "alpha")
        .expect("alpha is listed");
    assert_eq!(alpha.agent, "shared");
    assert_eq!(alpha.description.as_deref(), Some("Checks the alpha thing"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn installing_never_overwrites_a_file_that_differs_until_told_to() {
    let root = scratch("skill-differs");
    let locations = skills_at(&root);
    let file = root.join("claude").join("skills/dawsha/SKILL.md");
    std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
    std::fs::write(&file, "my own words").expect("written");

    let asked = change_dawsha_skill(Some(&locations), &SkillOp::Install, &[]).expect("asks");
    assert_eq!(asked.differs, vec![file.clone()]);
    assert_eq!(
        std::fs::read_to_string(&file).expect("read"),
        "my own words"
    );
    assert_eq!(
        asked.status.codex,
        InstallState::Missing,
        "nothing is written yet"
    );

    let replaced = change_dawsha_skill(Some(&locations), &SkillOp::Replace, &[]).expect("replaces");
    assert!(replaced.differs.is_empty());
    assert_eq!(replaced.status.claude, InstallState::Installed);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_differing_file_is_asked_about_by_name_before_it_is_replaced() {
    let mut app = window();
    let waiting = |app: &mut App| {
        let _ = update(
            app,
            Msg::SkillChanged(
                SkillOp::Install,
                Ok(dawsha_desktop::skills_service::SkillsUpdate {
                    entries: Vec::new(),
                    status: unknown_status(),
                    differs: vec![PathBuf::from("claude/skills/dawsha/SKILL.md")],
                }),
            ),
        );
    };
    waiting(&mut app);
    assert_eq!(app.panel.skills.replace.len(), 1);
    assert!(app.panel.skills.message.is_none(), "nothing was installed");
    let _ = update(&mut app, Msg::CancelReplaceSkill);
    assert!(app.panel.skills.replace.is_empty());
    assert!(!app.panel.skills.busy);

    waiting(&mut app);
    let _ = update(&mut app, Msg::ConfirmReplaceSkill);
    assert!(app.panel.skills.replace.is_empty());
    assert!(app.panel.skills.busy);
}
