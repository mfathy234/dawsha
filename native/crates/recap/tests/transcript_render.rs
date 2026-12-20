//! Ported from tests/unit/transcript.test.ts: Markdown and HTML output, and file names.

mod common;

use chrono::{Local, TimeZone};
use common::{doc, tool};
use dawsha_recap::transcript::{Entry, Format};
use dawsha_recap::transcript_name::{format_from_path, sanitize_name_part, transcript_file_name};
use dawsha_recap::transcript_render::{render_html, render_markdown};

const ESC: char = '\u{1b}';

#[test]
fn markdown_writes_the_header_block_then_the_turns() {
    let md = render_markdown(&doc());
    assert!(md.starts_with("# Add dark mode toggle\n"));
    for row in [
        "**Agent:** Claude",
        "**Model:** claude-opus-5-5",
        "**Project:** acme-web",
        "**Folder:** C:\\work\\acme-web",
        "**Started:** 2026-10-08 09:12 UTC",
        "**Last activity:** 2026-10-08 09:30 UTC",
        "**Session:** abc-123",
    ] {
        assert!(md.contains(row), "missing {row}");
    }
    assert!(md.contains("### User\n\n> Add a dark mode toggle"));
    assert!(md.contains("### Assistant\n\nLooking at it.\n\n- **Read** `src/settings.ts`"));
}

#[test]
fn markdown_quotes_prompts_line_by_line_and_closes_an_open_fence() {
    let mut transcript = doc();
    transcript.entries = vec![
        Entry::User("a\n\nb".into()),
        Entry::Assistant("```ts\nlet x".into()),
    ];
    let md = render_markdown(&transcript);
    assert!(md.contains("> a\n>\n> b"));
    assert!(md.contains("```ts\nlet x\n```"));
}

#[test]
fn markdown_keeps_backticks_in_tool_arguments_from_breaking_the_span() {
    let mut transcript = doc();
    transcript.entries = vec![tool("Bash", "echo `date`")];
    assert!(render_markdown(&transcript).contains("- **Bash** `` echo `date` ``"));
}

#[test]
fn markdown_says_so_for_an_empty_session() {
    let mut transcript = doc();
    transcript.entries = Vec::new();
    assert!(render_markdown(&transcript).contains("_No messages in this session._"));
}

#[test]
fn markdown_omits_unknown_header_rows() {
    let mut transcript = doc();
    transcript.model = None;
    transcript.session_id = None;
    transcript.started_at = None;
    transcript.ended_at = None;
    let md = render_markdown(&transcript);
    assert!(!md.contains("**Model:**"));
    assert!(!md.contains("**Session:**"));
    assert!(!md.contains("**Started:**"));
}

#[test]
fn markdown_appends_the_changes_section() {
    let mut transcript = doc();
    transcript.changes = Some(" a.txt | 2 +-\n 1 file changed".into());
    assert!(render_markdown(&transcript)
        .contains("## Changes\n\n```\n a.txt | 2 +-\n 1 file changed\n```"));
}

#[test]
fn markdown_exports_terminal_text_as_a_fenced_block_and_says_so() {
    let mut transcript = doc();
    transcript.entries = Vec::new();
    transcript.session_id = None;
    transcript.scrollback = Some(format!("{ESC}[32mgreen{ESC}[0m line\n\n\n"));
    let md = render_markdown(&transcript);
    assert!(md.contains("**Source:** Terminal text only"));
    assert!(md.contains("## Terminal output\n\n```\ngreen line\n```"));
    assert!(!md.contains("## Conversation"));
}

#[test]
fn markdown_uses_a_longer_fence_when_the_terminal_text_has_one() {
    let mut transcript = doc();
    transcript.entries = Vec::new();
    transcript.scrollback = Some("```\ninner\n```".into());
    assert!(render_markdown(&transcript).contains("````\n```\ninner\n```\n````"));
}

#[test]
fn html_is_a_self_contained_page_with_light_and_dark_colours() {
    let mut transcript = doc();
    transcript.title = "<script>alert(1)</script>".into();
    transcript.entries = vec![
        Entry::User("a & b <b>x</b> \"q\"".into()),
        tool("Bash", "<img onerror=x>"),
    ];
    let html = render_html(&transcript);
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    assert!(html.contains("prefers-color-scheme:dark"));
    assert!(!html.contains("<link"));
    assert!(!html.contains("<script"));
    assert!(!html.contains("src="));
    assert!(!html.contains("http://") && !html.contains("https://"));
}

#[test]
fn html_escapes_every_piece_of_content() {
    let mut transcript = doc();
    transcript.title = "<script>alert(1)</script>".into();
    transcript.entries = vec![
        Entry::User("a & b <b>x</b> \"q\"".into()),
        tool("Bash", "<img onerror=x>"),
    ];
    let html = render_html(&transcript);
    assert!(!html.contains("<img onerror"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("a &amp; b &lt;b&gt;x&lt;/b&gt; &quot;q&quot;"));
    assert!(html.contains("<b>Bash</b> &lt;img onerror=x&gt;"));
}

#[test]
fn html_renders_the_fallback_and_empty_states() {
    let mut terminal = doc();
    terminal.entries = Vec::new();
    terminal.scrollback = Some("x < y".into());
    assert!(render_html(&terminal).contains("<pre>x &lt; y</pre>"));
    let mut empty = doc();
    empty.entries = Vec::new();
    assert!(render_html(&empty).contains("No messages in this session."));
}

#[test]
fn html_includes_changes_when_given() {
    let mut transcript = doc();
    transcript.changes = Some("a | 1 +".into());
    assert!(render_html(&transcript).contains("<h2>Changes</h2>\n<pre>a | 1 +</pre>"));
}

fn local_day(day: u32) -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 10, day, 12, 0, 0)
        .earliest()
        .expect("a local time that exists")
}

#[test]
fn file_names_carry_project_title_and_date() {
    assert_eq!(
        transcript_file_name(
            "acme-web",
            Some("Add dark mode toggle"),
            "Claude",
            local_day(9),
            Format::Markdown
        ),
        "acme-web-Add-dark-mode-toggle-2026-10-09.md"
    );
}

#[test]
fn file_names_fall_back_to_the_agent_and_pick_the_extension() {
    assert_eq!(
        transcript_file_name("billing api", None, "Codex", local_day(9), Format::Html),
        "billing-api-Codex-2026-10-09.html"
    );
}

#[test]
fn file_names_remove_characters_windows_rejects_and_trailing_dots() {
    assert_eq!(
        sanitize_name_part("Fix: a/b\\c*d?\"e\"<f>|g.  ", 50),
        "Fix-a-b-c-d-e-f-g"
    );
    assert_eq!(sanitize_name_part("...", 10), "");
}

#[test]
fn file_name_parts_are_limited_in_length() {
    assert_eq!(sanitize_name_part(&"x".repeat(200), 50).chars().count(), 50);
}

#[test]
fn file_names_keep_arabic_text() {
    assert_eq!(sanitize_name_part("مرحبا بالعالم", 50), "مرحبا-بالعالم");
}

#[test]
fn the_format_comes_from_the_chosen_path() {
    assert_eq!(format_from_path("C:\\a\\b.HTML"), Format::Html);
    assert_eq!(format_from_path("C:\\a\\b.md"), Format::Markdown);
    assert_eq!(format_from_path("C:\\a\\b"), Format::Markdown);
}
