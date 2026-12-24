//! Window message and temporary-folder tests for project icons, worktrees, and work reports.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::home_data::{HomeLoad, HomeUsage};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::usage_view::{Summary, UsageView};
use dawsha_recap::work_dashboard::{WorkCounts, WorkPeriod, WorkReport};
use dawsha_recap::work_recap::TodayRecap;
use dawsha_recap::work_worktrees::ProjectGroup;
use iced::window;
use std::collections::HashMap;
use std::fs;

fn report(period: WorkPeriod, total: usize) -> WorkReport {
    WorkReport {
        period,
        start: 1_800_000_000_000,
        end: 1_800_086_400_000,
        total,
        counts: WorkCounts::default(),
        items: Vec::new(),
        projects: Vec::new(),
        buckets: Vec::new(),
    }
}

#[test]
fn home_load_reaches_worktree_groups_and_all_three_work_reports() {
    let root = temp_root().join(format!("dawsha-project-home-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("old test folder is removed");
    }
    fs::create_dir_all(root.join(".dawsha")).expect("project folder is available");
    fs::write(
        root.join(".dawsha/icon.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#,
    )
    .expect("detected icon is written");
    let root_text = root.to_string_lossy().into_owned();
    let worktree = format!("{root_text}-feature");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Home;
    app.settings.recent_folders = vec![root_text.clone(), worktree.clone()];
    let mut groups = HashMap::new();
    groups.insert(
        root_text.clone(),
        ProjectGroup {
            root_id: root_text.clone(),
            worktree: None,
        },
    );
    groups.insert(
        worktree.clone(),
        ProjectGroup {
            root_id: root_text.clone(),
            worktree: Some("feature".into()),
        },
    );
    let work = [
        report(WorkPeriod::Today, 1),
        report(WorkPeriod::Week, 4),
        report(WorkPeriod::Week, 2),
    ];
    let _task = update(
        &mut app,
        Msg::HomeLoaded(Box::new(HomeLoad {
            recap: Ok(TodayRecap {
                rows: Vec::new(),
                total_ms: 0,
                total_files: 0,
                total_added: 0,
                total_removed: 0,
                total_cost_usd: None,
            }),
            day: Ok(Vec::new()),
            usage: Ok(HomeUsage {
                view: UsageView {
                    today: Summary::default(),
                    week: Summary::default(),
                    month: Summary::default(),
                    notes: Vec::new(),
                },
                hourly: Vec::new(),
            }),
            reports: Ok(work),
            project_groups: groups,
            detected_icons: Ok(HashMap::from([(
                root_text.clone(),
                Some(".dawsha/icon.svg".into()),
            )])),
            icon_paths: HashMap::from([(
                root_text.clone(),
                dawsha_desktop::project_picture::load(
                    &root.join(".dawsha/icon.svg").to_string_lossy(),
                ),
            )]),
        })),
    );
    assert_eq!(
        app.home.reports.as_ref().map(|reports| reports[1].total),
        Some(4)
    );
    assert_eq!(app.home.project_groups[&worktree].root_id, root_text);
    assert_eq!(
        app.home.detected_icons[&root.to_string_lossy().into_owned()],
        Some(".dawsha/icon.svg".into())
    );
    assert!(app.home.icon_paths[&root.to_string_lossy().into_owned()]
        .as_ref()
        .is_some_and(|picture| picture.path.ends_with("icon.svg")));
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    fs::remove_dir_all(root).expect("temporary project folder is removed");
}

#[test]
fn project_icon_picker_message_saves_only_a_valid_project_local_file() {
    let root = temp_root().join(format!("dawsha-project-icon-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).expect("old test folder is removed");
    }
    fs::create_dir_all(&root).expect("project folder is available");
    let icon = root.join("custom.svg");
    fs::write(&icon, "<svg/>").expect("test icon is written");
    let folder = root.to_string_lossy().into_owned();
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.settings.recent_folders = vec![folder.clone()];
    let _ = update(&mut app, Msg::OpenProjectSettings(folder.clone()));
    assert_eq!(app.home.project_settings.as_deref(), Some(folder.as_str()));
    {
        let _settings_view = dawsha_desktop::view::view(&app, window::Id::unique());
    }
    let valid =
        dawsha_desktop::project_icons::validate_project_icon(&folder, &icon.to_string_lossy())
            .expect("local icon passes validation");
    let _task = update(
        &mut app,
        Msg::ProjectIconPicked {
            folder: folder.clone(),
            result: Ok(Some(valid)),
        },
    );
    assert_eq!(
        app.settings.project_icons.get(&folder),
        Some(&icon.to_string_lossy().into_owned())
    );
    let _ = update(&mut app, Msg::CloseProjectSettings);
    assert!(app.home.project_settings.is_none());
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
    fs::remove_dir_all(root).expect("temporary project folder is removed");
}

/// The temp folder by its full name: some PCs hand it out shortened (RUNNER~1), the app saves it in full.
fn temp_root() -> std::path::PathBuf {
    let temp = std::env::temp_dir();
    let full = std::fs::canonicalize(&temp).unwrap_or(temp);
    let text = full.to_string_lossy().into_owned();
    std::path::PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}
