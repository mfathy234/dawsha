//! Notification wording, ported from the Dawsha 1 notify content tests.
use dawsha_system::{
    asking_line, notify_text, toast_shows_whole, toast_xml, NotificationAction, PermissionDetail,
    ToastContent,
};

fn detail(tool: &str, target: &str) -> PermissionDetail {
    PermissionDetail {
        tool: tool.into(),
        target: target.into(),
    }
}

#[test]
fn asking_line_says_what_the_agent_wants_to_run_or_edit() {
    assert_eq!(
        asking_line(Some(&detail("Bash", "npm run build"))),
        "Wants to run npm run build"
    );
    assert_eq!(
        asking_line(Some(&detail("Edit", "src/app.ts"))),
        "Wants to edit src/app.ts"
    );
    assert_eq!(
        asking_line(Some(&detail("Write", "notes.md"))),
        "Wants to write notes.md"
    );
    assert_eq!(
        asking_line(Some(&detail("WebFetch", "https://example.com"))),
        "Wants to use WebFetch: https://example.com"
    );
}

#[test]
fn notify_text_words_needs_and_done_notices() {
    let needs = notify_text(
        "Build",
        true,
        Some("app"),
        "claude",
        Some(&detail("Bash", "make")),
        None,
    );
    assert_eq!(needs.title, "Build needs you");
    assert_eq!(needs.body, "Wants to run make");
    let done = notify_text("جلسة", false, Some("مشروع"), "codex", None, Some("Done."));
    assert_eq!(done.title, "جلسة is done");
    assert_eq!(done.body, "Done.");
    assert_eq!(done.attribution, "مشروع · Codex");
    let silent = notify_text("Build", false, None, "shell", None, None);
    assert_eq!(silent.body, "Finished and waiting for you.");
}

#[test]
fn toast_xml_lays_out_title_body_and_attribution_and_escapes() {
    let xml = toast_xml(&ToastContent {
        title: "Fix <login> & \"auth\"".into(),
        body: "It's done".into(),
        attribution: Some("app · Codex".into()),
        silent: false,
        actions: Vec::new(),
    });
    assert!(
        xml.contains("<text hint-maxLines=\"1\">Fix &lt;login&gt; &amp; &quot;auth&quot;</text>")
    );
    assert!(xml.contains("<text>It&apos;s done</text>"));
    assert!(xml.contains("<text placement=\"attribution\">app · Codex</text>"));
    assert!(!xml.contains("silent=\"true\""));
}

#[test]
fn toast_xml_renders_escaped_protocol_actions_only_for_permission_notices() {
    let actions = vec![
        NotificationAction {
            content: "Allow".into(),
            arguments: "dawsha-action:allow?pane=p&request=abc".into(),
        },
        NotificationAction {
            content: "Deny".into(),
            arguments: "dawsha-action:deny?pane=p&request=abc".into(),
        },
    ];
    let xml = toast_xml(&ToastContent {
        title: "Permission".into(),
        body: "Review".into(),
        attribution: None,
        silent: true,
        actions,
    });
    assert!(xml.contains("<actions>"));
    assert!(xml.contains("<action content=\"Allow\" arguments=\"dawsha-action:allow?pane=p&amp;request=abc\" activationType=\"protocol\"/>"));
    assert!(xml.contains("content=\"Deny\""));
    let plain = toast_xml(&ToastContent {
        title: "Done".into(),
        body: "Finished".into(),
        attribution: None,
        silent: false,
        actions: Vec::new(),
    });
    assert!(!plain.contains("<actions>"));
}

#[test]
fn a_toast_says_a_command_whole_only_when_nothing_of_it_is_cut_or_joined() {
    assert!(toast_shows_whole("npm run build"));
    assert!(!toast_shows_whole(&"echo a; ".repeat(30)));
    assert!(!toast_shows_whole("npm run build\nrm -rf dist"));
}
