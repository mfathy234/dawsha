//! The short names sessions get from their first request: the same answers as the released app, and nothing private in them.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::pane::{name_panes, Kind, Pane};
use dawsha_desktop::session_title::{short, Topic};

#[test]
fn requests_become_the_released_apps_titles() {
    for (prompt, title) in [
        (
            "Can you fix the login redirect?",
            Some("Fix the login redirect"),
        ),
        (
            "Could you please help me fix flaky tests?",
            Some("Fix flaky tests"),
        ),
        (
            r#"based on stage read this repo "C:\Users\me\Downloads\security-report.html" and fix every finding"#,
            Some("Fix every security report finding"),
        ),
        (
            r"Fix C:\work\app\src\auth.ts and add login tests",
            Some("Fix and add login tests"),
        ),
        (
            "Please inspect https://example.com/a?q=secret and fix the redirect",
            Some("Fix the redirect"),
        ),
        (
            "```ts\nconst secret = 1\n```\nPlease fix the timeout",
            Some("Fix the timeout"),
        ),
        (
            "Fix 'quoted private text' before release",
            Some("Fix before release"),
        ),
        (
            "Fix /home/me/app/auth.ts before release",
            Some("Fix before release"),
        ),
        (
            "إصلاح مشكلة تسجيل الدخول وإضافة اختبارات جديدة للتطبيق",
            Some("إصلاح مشكلة تسجيل الدخول وإضافة اختبارات"),
        ),
        ("  أصلح الخطأ،  ", Some("أصلح الخطأ")),
        ("", None),
        (
            "Refactor the invoice export so the CSV columns come from one list.",
            Some("Refactor the invoice export"),
        ),
        (
            "The login test in the web app is flaky. It waits.",
            Some("Login test in the web app"),
        ),
        (
            "Investigate authentication configuration validation errors after deployment",
            Some("Investigate authentication configuration"),
        ),
    ] {
        assert_eq!(short(prompt).as_deref(), title, "{prompt}");
    }
}

fn pane(id: u64, session: &str, topic: Option<(&str, &str)>) -> Pane {
    let snapshot = Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 80,
        rows: 1,
        lines: vec![String::new()],
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    };
    let mut pane = Pane::new(snapshot, Kind::Claude);
    pane.agent_session = Some(session.into());
    pane.topic = topic.map(|(of, title)| Topic {
        of: of.into(),
        title: title.into(),
        manual: false,
    });
    pane
}

#[test]
fn a_given_name_wins_equal_titles_are_numbered_and_another_sessions_title_never_shows() {
    let mut panes = vec![
        pane(1, "a", Some(("a", "Fix login"))),
        pane(2, "b", Some(("b", "Fix login"))),
        pane(3, "c", Some(("old", "Something else"))),
        pane(4, "d", Some(("d", "Fix login"))),
    ];
    panes[3].mine.name = Some("Mine".into());
    name_panes(&mut panes);
    let names: Vec<&str> = panes.iter().map(|pane| pane.name.as_str()).collect();
    assert_eq!(names, ["Fix login", "Fix login 2", "Claude Code 3", "Mine"]);
}
