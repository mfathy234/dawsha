//! The sidebar's words, order, groups and rows, as the Electron app has them.
use dawsha_desktop::frame::model::*;
use dawsha_desktop::frame::project::{Project, SidebarPrefs, Sort};
use dawsha_desktop::frame::rows::{self, Input, Row};
use dawsha_desktop::settings::{self, Settings};
use std::collections::HashSet;

fn session(id: u64, project: &Project, state: State) -> Session {
    Session {
        pane: usize::try_from(id).unwrap(),
        id,
        title: format!("Claude Code {id}"),
        project: project.id.clone(),
        state,
        secs: 30,
        at: id * 1000,
    }
}

#[test]
fn the_status_line_counts_agents_only_while_working() {
    assert_eq!(status_line(State::Working, 2), "Working · 2 agents");
    assert_eq!(status_line(State::Working, 1), "Working · 1 agent");
    assert_eq!(status_line(State::Idle, 2), "Idle");
    assert_eq!(status_line(State::Needs, 0), "Needs you");
}

#[test]
fn times_step_as_in_electron() {
    assert_eq!(span_short(9), "");
    assert_eq!(span_short(19), "10s");
    assert_eq!(span_short(125), "2m");
    assert_eq!(span_short(7200), "2h");
    assert_eq!(span_short(200_000), "2d");
    assert_eq!(session_time(State::Idle, 500), "");
}

#[test]
fn a_project_says_needs_then_working_then_the_count() {
    use State::*;
    assert_eq!(
        project_state(&[Needs, Working]),
        Some(ProjectState::Needs("1 needs you".into()))
    );
    assert_eq!(project_state(&[Working, Idle]), Some(ProjectState::Working));
    assert_eq!(
        project_state(&[Idle, Idle, Exited]),
        Some(ProjectState::Count(2))
    );
    assert_eq!(project_state(&[]), None);
}

#[test]
fn letters_and_colours_match_electron() {
    assert_eq!(monogram("acme-web"), "AW");
    assert_eq!(monogram("Smoke"), "SM");
    assert_eq!(monogram("مشروع الفواتير"), "ما");
    assert_eq!(project_color("Acme ", None), project_color("acme", None));
    // djb2 of "a" is 177670, which is 6 modulo 8.
    assert_eq!(project_color("a", None), PROJECT_COLORS[6]);
    assert_eq!(project_color("a", Some("#8fb38a")), 0x8fb38a);
}

#[test]
fn projects_without_sessions_go_quiet_and_pins_stay_first() {
    let mut beta = Project::new("C:\\w\\beta");
    beta.pinned = true;
    let (alpha, gamma) = (Project::new("C:\\w\\alpha"), Project::new("C:\\w\\gamma"));
    let sessions = vec![session(1, &gamma, State::Idle)];
    let all = [alpha.clone(), gamma.clone(), beta.clone()];
    let sorted = sort_projects(&all, Sort::Name, &sessions);
    let names: Vec<&str> = sorted.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["beta", "alpha", "gamma"]);
    let grouped = zones(&sorted, &sessions, "", false);
    assert_eq!(grouped.active[0].project.name, "gamma");
    assert_eq!(grouped.pinned[0].project.name, "beta");
    assert_eq!(grouped.quiet[0].project.name, "alpha");
    assert_eq!(zones(&sorted, &sessions, "", true).hidden, 2);
    let found = zones(&sorted, &sessions, "code 1", false);
    assert_eq!(found.active.len(), 1);
    assert_eq!(found.active[0].project.name, "gamma");
}

#[test]
fn waiting_sessions_are_listed_above_and_dimmed_in_their_project() {
    let project = Project::new("C:\\w\\alpha");
    let sessions = vec![
        session(1, &project, State::Idle),
        session(2, &project, State::Needs),
    ];
    let grouped = zones(std::slice::from_ref(&project), &sessions, "", false);
    let (open_quiet, missing) = (HashSet::new(), HashSet::new());
    let mut input = Input {
        zones: &grouped,
        sessions: &sessions,
        folded: &[],
        open_quiet: &open_quiet,
        missing: &missing,
        filtering: false,
        any_project: true,
    };
    let list = rows::rows(&input);
    assert_eq!(list[0], Row::NeedsHead(1));
    assert_eq!(list[1], Row::Waiting(1));
    assert_eq!(list[2], Row::Head);
    assert_eq!(
        list[5],
        Row::Session {
            at: 1,
            dimmed: true
        }
    );
    let folded = [project.id.clone()];
    input.folded = &folded;
    assert!(!rows::rows(&input)
        .iter()
        .any(|r| matches!(r, Row::Session { .. })));
}

#[test]
fn only_the_rows_in_view_are_built() {
    let list = vec![
        Row::Session {
            at: 0,
            dimmed: false
        };
        100
    ];
    let top = rows::visible(&list, 0.0, 600.0);
    assert_eq!(top.start, 0);
    assert!(top.end < 20 && top.below > 0.0);
    let middle = rows::visible(&list, 2700.0, 600.0);
    assert!(middle.start > 40 && middle.end < 70);
    let total = 100.0 * (52.0 + rows::GAP);
    let built: f32 = (middle.end - middle.start) as f32 * (52.0 + rows::GAP);
    assert!((middle.above + built + middle.below - total).abs() < 0.5);
    // An offset left from a longer list still shows rows.
    let short = rows::visible(&list[..3], 4000.0, 600.0);
    assert_eq!((short.start, short.end), (0, 3));
}

#[test]
fn the_sidebar_is_kept_between_starts_with_electrons_keys() {
    let mut settings = Settings::default();
    settings.sidebar.add_folder("C:\\w\\مشروع");
    settings.sidebar.add_folder("c:/w/مشروع/");
    settings.sidebar.sort = Sort::Manual;
    settings.sidebar.hide_empty = true;
    settings.sidebar.collapsed = true;
    let id = settings.sidebar.projects[0].id.clone();
    settings.sidebar.toggle_fold(&id);
    assert_eq!(settings.sidebar.projects.len(), 1);
    let text = settings::to_json(&settings);
    for key in [
        "sidebarSort",
        "sidebarHideEmpty",
        "foldedProjects",
        "sidebarCollapsed",
    ] {
        assert!(text.contains(key), "{key}");
    }
    let (read, warnings) = settings::parse(&text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(read.sidebar, settings.sidebar);
}

#[test]
fn an_older_settings_file_lists_its_folders_as_projects() {
    let (read, _) = settings::parse(r#"{"folder":"C:\\w\\a","recentFolders":["C:\\w\\b"]}"#);
    let names: Vec<&str> = read
        .sidebar
        .projects
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
}

#[test]
fn forty_projects_are_all_kept_and_manual_moves_stay_in_their_group() {
    let mut prefs = SidebarPrefs::default();
    for n in 0..40 {
        prefs.add_folder(&format!("C:\\w\\p{n}"));
    }
    assert_eq!(prefs.projects.len(), 40);
    prefs.projects[1].pinned = true;
    let shown: Vec<String> = sort_projects(&prefs.projects, Sort::Manual, &[])
        .iter()
        .map(|p| p.id.clone())
        .collect();
    prefs.move_from_display(&shown, &shown[1], true);
    assert_eq!(
        prefs.sort,
        Sort::Recent,
        "a move across the pins does nothing"
    );
    prefs.move_from_display(&shown, &shown[2], true);
    let names: Vec<&str> = prefs.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names[..3],
        ["p1", "p2", "p0"],
        "a pinned project stays first"
    );
}
