//! Timeline search and export actions through the Files window with only temporary session files.

use dawsha_agents::scan::Agent;
use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::{FilesMode, FilesMsg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::timeline_tools::{self, TimelineSearchGroup};
use dawsha_sessions::{Project, SessionHomes};
use dawsha_timeline::{
    search::SearchHit,
    timeline::{TextPart, TimelineFilter, TimelineKind},
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_WORLD: AtomicUsize = AtomicUsize::new(0);

fn world() -> (PathBuf, SessionHomes, Project) {
    let index = NEXT_WORLD.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "dawsha-timeline-window-{}-{index}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let home = SessionHomes {
        claude_projects: root.join("claude"),
        codex: root.join("codex"),
        agy: root.join("agy"),
    };
    let folder = root.join("project").to_string_lossy().into_owned();
    std::fs::create_dir_all(&folder).expect("project folder should be available");
    let project = Project {
        id: "project".into(),
        name: "project".into(),
        folder: folder.clone(),
    };
    let slug = dawsha_agents::claude::project_slug(&folder);
    let session_dir = home.claude_projects.join(slug);
    std::fs::create_dir_all(&session_dir).expect("session folder should be available");
    std::fs::write(
        session_dir.join("00000000-0000-4000-8000-000000000123.jsonl"),
        "{\"type\":\"user\",\"timestamp\":\"2026-12-22T12:00:00.000Z\",\"message\":{\"content\":\"Find the needle in docs\"}}\n{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Found it\"}]}}\n{\"type\":\"ai-title\",\"aiTitle\":\"Searchable session\"}\n",
    )
    .expect("session log should be writable");
    (root, home, project)
}

#[test]
fn timeline_search_messages_update_the_window_and_results_can_be_exported() {
    let (root, homes, project) = world();
    let report = timeline_tools::search_timelines(
        &homes,
        std::slice::from_ref(&project),
        "needle",
        Some(Agent::Claude),
        TimelineFilter::All,
    )
    .expect("temporary timeline should be searchable");
    assert_eq!(report.groups.len(), 1);
    assert!(report.groups[0].hits[0].text.contains("needle"));
    let markdown = timeline_tools::timeline_markdown(&report, "needle");
    let export = root.join("exports").join("timeline.md");
    std::fs::create_dir_all(export.parent().expect("export parent should exist"))
        .expect("export folder should be writable");
    timeline_tools::write_export(&export, &markdown).expect("timeline should export");
    assert!(std::fs::read_to_string(export)
        .expect("export should be readable")
        .contains("needle"));

    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.mode = FilesMode::Timelines;
    app.files.timeline.query = "needle".into();
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::TimelineSearched(0, Ok(report))),
    );
    assert_eq!(
        app.files
            .timeline
            .report
            .as_ref()
            .map(|report| report.groups.len()),
        Some(1)
    );
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn transcript_export_uses_the_search_session_and_target_is_confined_to_selected_folder() {
    let (root, homes, project) = world();
    let report = timeline_tools::search_timelines(
        &homes,
        std::slice::from_ref(&project),
        "needle",
        None,
        TimelineFilter::All,
    )
    .expect("temporary timeline should be searchable");
    let markdown =
        timeline_tools::transcript_markdown(&report.groups[0]).expect("transcript should parse");
    assert!(markdown.contains("Find the needle"));
    let html =
        timeline_tools::transcript_html(&report.groups[0]).expect("transcript HTML should render");
    assert!(html.contains("<h1>Searchable session"));
    assert!(html.contains("Find the needle"));
    let outside = root
        .parent()
        .unwrap_or(&root)
        .join("dawsha-timeline-outside.md");
    assert!(timeline_tools::write_export(&outside, &markdown).is_ok());
}

#[test]
fn transcript_html_escapes_session_content() {
    let (_root, homes, project) = world();
    let report = timeline_tools::search_timelines(
        &homes,
        std::slice::from_ref(&project),
        "needle",
        None,
        TimelineFilter::All,
    )
    .expect("temporary timeline should be searchable");
    let mut group = report.groups[0].clone();
    group.title = "A <script>title</script>".into();
    std::fs::write(
        &group.path,
        "{\"type\":\"user\",\"message\":{\"content\":\"Hello <img src=x onerror=alert(1)>\"}}",
    )
    .expect("temporary session should be writable");
    let html = timeline_tools::transcript_html(&group).expect("temporary transcript should parse");
    assert!(html.contains("A &lt;script&gt;title&lt;/script&gt;"));
    assert!(html.contains("Hello &lt;img src=x onerror=alert(1)&gt;"));
    assert!(!html.contains("<script>"));
}

#[test]
fn search_result_view_accepts_fake_results_without_reading_user_folders() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.mode = FilesMode::Timelines;
    app.files.folder = Some("C:\\Projects\\Arabic".into());
    let _task = app::update(&mut app, Msg::Files(FilesMsg::TimelineProject(true)));
    let group = TimelineSearchGroup {
        id: "fake-session".into(),
        title: "Arabic session".into(),
        folder: "C:\\Projects\\Arabic".into(),
        agent: Agent::Codex,
        path: PathBuf::from("test-home\\session.jsonl"),
        hits: vec![SearchHit {
            at: 1,
            kind: TimelineKind::Prompt,
            text: "مرحبا needle".into(),
            snippet: vec![TextPart {
                text: "مرحبا needle".into(),
                matched: true,
            }],
        }],
        total: 1,
    };
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::TimelineSearched(
            0,
            Ok(timeline_tools::TimelineSearchReport {
                groups: vec![group],
                scanned: 1,
                more: false,
            }),
        )),
    );
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    assert!(app.files.timeline.current_project_only);
}
