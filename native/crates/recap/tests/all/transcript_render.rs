//! Ported from tests/unit/transcript.test.ts: Markdown and HTML output, and file names.

use crate::common::{doc, tool};
use dawsha_recap::transcript::Entry;
use dawsha_recap::transcript_name::sanitize_name_part;
use dawsha_recap::transcript_render::{render_html, render_markdown};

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
fn file_names_remove_characters_windows_rejects_and_trailing_dots() {
    assert_eq!(
        sanitize_name_part("Fix: a/b\\c*d?\"e\"<f>|g.  ", 50),
        "Fix-a-b-c-d-e-f-g"
    );
    assert_eq!(sanitize_name_part("...", 10), "");
}
