//! Notification wording, ported from the Electron notify content tests.
use dawsha_system::{
    asking_line, notify_attribution, notify_text, reply_snippet, toast_xml, NotificationAction,
    PermissionDetail, ToastContent,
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
fn asking_line_falls_back_when_the_prompt_names_nothing() {
    assert_eq!(
        asking_line(Some(&detail("Requested action", ""))),
        "Waiting for your approval"
    );
    assert_eq!(asking_line(None), "Waiting for your approval");
}

#[test]
fn asking_line_keeps_a_long_command_to_one_readable_line() {
    let long = format!("npm test {}\nsecond line", "x".repeat(300));
    let line = asking_line(Some(&detail("Bash", &long)));
    assert!(line.chars().count() <= 140);
    assert!(!line.contains('\n'));
    assert!(line.ends_with('…'));
}

#[test]
fn reply_snippet_takes_the_last_lines_without_markdown_marks() {
    assert_eq!(
        reply_snippet("Working on it\n\n## Done\n- **Bumped** the version to `1.8.5`.\n")
            .as_deref(),
        Some("Done Bumped the version to 1.8.5.")
    );
}

#[test]
fn reply_snippet_keeps_numbers_that_are_not_list_markers() {
    assert_eq!(
        reply_snippet("2026 was a good year").as_deref(),
        Some("2026 was a good year")
    );
    assert_eq!(
        reply_snippet("1. first step").as_deref(),
        Some("first step")
    );
    assert_eq!(reply_snippet("-5 degrees").as_deref(), Some("-5 degrees"));
}

#[test]
fn reply_snippet_is_null_for_an_empty_reply_and_capped_otherwise() {
    assert_eq!(reply_snippet("  \n \n"), None);
    let capped = reply_snippet(&"word ".repeat(100)).expect("snippet");
    assert!(capped.chars().count() <= 140);
    assert!(capped.starts_with('…'));
}

#[test]
fn reply_snippet_handles_arabic_text() {
    assert_eq!(
        reply_snippet("## تم\n- **اكتمل**").as_deref(),
        Some("تم اكتمل")
    );
}

#[test]
fn notify_attribution_names_the_project_and_the_agent() {
    assert_eq!(
        notify_attribution(Some("dawsha"), "claude"),
        "dawsha · Claude Code"
    );
    assert_eq!(notify_attribution(None, "shell"), "Shell");
    assert_eq!(notify_attribution(Some(""), "agy"), "Antigravity");
    assert_eq!(notify_attribution(Some("مشروع"), "codex"), "مشروع · Codex");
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
fn toast_xml_mutes_the_sound_and_leaves_out_an_empty_attribution() {
    let xml = toast_xml(&ToastContent {
        title: "t".into(),
        body: "b".into(),
        attribution: None,
        silent: true,
        actions: Vec::new(),
    });
    assert!(xml.contains("<audio silent=\"true\"/>"));
    assert!(!xml.contains("attribution"));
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
