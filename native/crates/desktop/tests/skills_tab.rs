use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::services::Locations;
use dawsha_desktop::settings::Settings;
use dawsha_desktop::skills_service::{
    change_dawsha_skill, export_one, load_skills, skill_open_path, SkillExport, SkillOp,
    SkillsLocations,
};
use dawsha_desktop::skills_view::{
    empty_line, export_label, install_summary, meta_line, skill_current, skill_installed, visible,
    SkillFilter, SkillKind,
};
use dawsha_skills::{InstallState, SkillEntry, SkillHomes, SkillLocations, SkillStatus};
use std::path::{Path, PathBuf};

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app.locations = Locations::default();
    app
}

fn entry(name: &str, agent: &str, kind: &str, path: &str) -> SkillEntry {
    SkillEntry {
        id: format!("{name}-{agent}-{kind}"),
        name: name.into(),
        kind: kind.into(),
        agent: agent.into(),
        scope: "user".into(),
        path: PathBuf::from(path),
        project: None,
        description: Some(format!("About {name}")),
        linked: false,
        link_target: None,
    }
}

fn sample() -> Vec<SkillEntry> {
    let mut project = entry(
        "review",
        "claude",
        "skill",
        "C:/work/app/.claude/skills/review",
    );
    project.project = Some(PathBuf::from("C:/work/app"));
    let mut linked = entry(
        "deploy",
        "shared",
        "skill",
        "C:/Users/me/.agents/skills/deploy",
    );
    linked.linked = true;
    linked.link_target = Some(PathBuf::from("D:/shared/deploy"));
    vec![
        entry(
            "writer",
            "codex",
            "skill",
            "C:/Users/me/.codex/skills/writer",
        ),
        project,
        linked,
        entry(
            "planner",
            "claude",
            "agent",
            "C:/Users/me/.claude/agents/planner.md",
        ),
    ]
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

#[test]
fn selecting_the_skills_tab_scans_once_and_the_session_tab_reads() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Skills));
    assert_eq!(app.panel.tab, PanelTab::Skills);
    assert!(
        app.panel.skills.busy,
        "opening the Skills tab starts a scan"
    );
    let _ = update(&mut app, Msg::SkillsLoaded(Err("stop".into())));
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Session));
    assert_eq!(app.panel.tab, PanelTab::Session);
    assert!(
        app.panel.session.loading,
        "opening the Session tab starts a read"
    );
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Accounts));
    assert_eq!(app.panel.tab, PanelTab::Accounts);
    assert!(app.panel.open);
}

#[test]
fn the_skills_scan_is_not_repeated_once_it_has_loaded() {
    let mut app = window();
    let _ = update(&mut app, Msg::TogglePanel);
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Skills));
    let _ = update(
        &mut app,
        Msg::SkillsLoaded(Ok(dawsha_desktop::skills_service::SkillsUpdate {
            entries: sample(),
            status: unknown_status(),
            differs: Vec::new(),
        })),
    );
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Accounts));
    let _ = update(&mut app, Msg::SelectTab(PanelTab::Skills));
    assert!(
        !app.panel.skills.busy,
        "a loaded list is kept until Refresh"
    );
}

fn unknown_status() -> SkillStatus {
    SkillStatus {
        claude: InstallState::Missing,
        codex: InstallState::Missing,
    }
}

#[test]
fn the_list_splits_skills_from_agents_and_filters_by_provider() {
    let items = sample();
    let skills = visible(&items, SkillKind::Skill, SkillFilter::All, "");
    assert_eq!(skills.len(), 3);
    let agents = visible(&items, SkillKind::Agent, SkillFilter::All, "");
    assert_eq!(agents.len(), 1);
    let claude = visible(&items, SkillKind::Skill, SkillFilter::Claude, "");
    assert_eq!(
        claude.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["review"]
    );
    let shared = visible(&items, SkillKind::Skill, SkillFilter::Shared, "");
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].name, "deploy");
}

#[test]
fn the_search_matches_every_word_across_name_path_and_project() {
    let items = sample();
    let by_project = visible(&items, SkillKind::Skill, SkillFilter::All, "APP review");
    assert_eq!(by_project.len(), 1);
    assert_eq!(by_project[0].name, "review");
    let by_path = visible(&items, SkillKind::Skill, SkillFilter::All, "codex writer");
    assert_eq!(by_path.len(), 1);
    let none = visible(&items, SkillKind::Skill, SkillFilter::All, "writer shared");
    assert!(none.is_empty(), "every word must match");
    assert_eq!(
        empty_line(SkillKind::Skill, "writer shared"),
        "No skills found for this search."
    );
    assert_eq!(
        empty_line(SkillKind::Agent, "  "),
        "No agents found for this filter."
    );
}

#[test]
fn an_arabic_search_term_matches_an_arabic_name() {
    let mut items = sample();
    items.push(entry(
        "مراجعة",
        "claude",
        "skill",
        "C:/Users/me/.claude/skills/مراجعة",
    ));
    let found = visible(&items, SkillKind::Skill, SkillFilter::All, "مراجعة");
    assert_eq!(found.len(), 1);
}

#[test]
fn export_labels_name_the_count_and_the_provider() {
    assert_eq!(
        export_label(0, SkillKind::Skill, SkillFilter::All),
        "Export skills"
    );
    assert_eq!(
        export_label(1, SkillKind::Agent, SkillFilter::All),
        "Export all 1 agent"
    );
    assert_eq!(
        export_label(3, SkillKind::Skill, SkillFilter::All),
        "Export all 3 skills"
    );
    assert_eq!(
        export_label(2, SkillKind::Skill, SkillFilter::Claude),
        "Export 2 Claude skills"
    );
    assert_eq!(
        export_label(2, SkillKind::Agent, SkillFilter::Shared),
        "Export 2 shared agents"
    );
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
fn rows_say_who_owns_the_item_and_where_it_lives() {
    let items = sample();
    assert_eq!(meta_line(&items[0]), "Codex · Your computer");
    assert_eq!(meta_line(&items[1]), "Claude Code · C:/work/app");
    assert_eq!(meta_line(&items[2]), "Shared · Your computer");
}

#[test]
fn the_dawsha_skill_summary_uses_the_settings_words() {
    let status = SkillStatus {
        claude: InstallState::Installed,
        codex: InstallState::Outdated,
    };
    assert_eq!(
        install_summary(&status),
        "Claude: installed. Codex: installed, an older copy."
    );
    assert!(skill_installed(&status));
    assert!(!skill_current(&status));
    assert!(!skill_installed(&unknown_status()));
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
fn installing_needs_no_confirmation() {
    let mut app = window();
    let _ = update(&mut app, Msg::ChangeDawshaSkill(SkillOp::Install));
    assert!(app.panel.skills.busy);
    assert!(!app.panel.skills.confirm_remove);
}

#[test]
fn a_failed_change_shows_its_reason_and_a_finished_one_says_what_happened() {
    let mut app = window();
    let _ = update(
        &mut app,
        Msg::SkillChanged(SkillOp::Remove, Err("locked".into())),
    );
    assert_eq!(app.panel.skills.error.as_deref(), Some("locked"));
    let status = unknown_status();
    let _ = update(
        &mut app,
        Msg::SkillChanged(
            SkillOp::Install,
            Ok(dawsha_desktop::skills_service::SkillsUpdate {
                entries: Vec::new(),
                status,
                differs: Vec::new(),
            }),
        ),
    );
    assert_eq!(
        app.panel.skills.message.as_deref(),
        Some("Installed the Dawsha skill")
    );
    assert!(app.panel.skills.error.is_none());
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
fn without_locations_nothing_is_read_or_changed() {
    assert!(load_skills(None, &[]).is_err());
    assert!(change_dawsha_skill(None, &SkillOp::Remove, &[]).is_err());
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

#[test]
fn opening_agent_status_in_settings_reads_the_skill_state() {
    let mut app = window();
    let _ = update(
        &mut app,
        Msg::SettingsSectionChanged(dawsha_desktop::app::SettingsSection::AgentStatus),
    );
    assert!(app.panel.skills.busy);
}
