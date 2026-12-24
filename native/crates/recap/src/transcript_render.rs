//! Writes a transcript document as Markdown or as one self-contained HTML page with light and dark colours.

use crate::transcript::{
    clean_text, collapse, group_turns, Entry, Format, Speaker, TranscriptDoc, Turn,
};
use chrono::{DateTime, Utc};

const NO_SESSION_NOTE: &str = "Terminal text only: no session file was found for this tab.";
const EMPTY_NOTE: &str = "No messages in this session.";

const HTML_STYLE: &str = r#":root{color-scheme:light dark;--bg:#fff;--fg:#1d2127;--muted:#5d6672;--line:#d9dee5;--panel:#f4f6f9;--user:#e8f0fe;--accent:#3157b8}
@media (prefers-color-scheme:dark){:root{--bg:#14171c;--fg:#e3e7ec;--muted:#98a2af;--line:#2b313a;--panel:#1c2027;--user:#1f2b44;--accent:#8aa9f2}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.55 system-ui,"Segoe UI",sans-serif}
main{max-width:860px;margin:0 auto;padding:32px 20px 64px}
h1{font-size:1.5rem;margin:0 0 16px}
h2{font-size:1.05rem;margin:32px 0 12px;color:var(--muted);text-transform:uppercase;letter-spacing:.06em}
h3{font-size:.8rem;margin:0 0 6px;color:var(--accent);text-transform:uppercase;letter-spacing:.06em}
dl{display:grid;grid-template-columns:max-content 1fr;gap:4px 16px;margin:0;padding:12px 16px;background:var(--panel);border:1px solid var(--line);border-radius:8px}
dt{color:var(--muted)}
dd{margin:0;overflow-wrap:anywhere}
.turn{margin:18px 0;padding:12px 16px;border:1px solid var(--line);border-radius:8px}
.turn.user{background:var(--user)}
.text,pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0 0 8px;font:inherit}
pre{font:13px/1.45 ui-monospace,Consolas,monospace;background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:12px;overflow:auto}
.tool{margin:2px 0;color:var(--muted);font:13px/1.4 ui-monospace,Consolas,monospace;overflow-wrap:anywhere}
.tool b{color:var(--fg)}
.note{color:var(--muted);font-style:italic}"#;

/// `2026-10-08 09:12 UTC`, or an empty text for a time that cannot be shown.
pub fn format_stamp(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .map(|at| format!("{} UTC", at.format("%Y-%m-%d %H:%M")))
        .unwrap_or_default()
}

/// The header rows of a transcript, with empty values left out; a terminal-only export says where its text came from.
fn meta_rows(doc: &TranscriptDoc) -> Vec<(&'static str, String)> {
    let rows: Vec<(&'static str, Option<String>)> = vec![
        ("Agent", Some(doc.agent.clone())),
        ("Model", doc.model.clone()),
        ("Project", Some(doc.project.clone())),
        ("Folder", Some(doc.folder.clone())),
        ("Started", doc.started_at.map(format_stamp)),
        ("Last activity", doc.ended_at.map(format_stamp)),
        ("Session", doc.session_id.clone()),
    ];
    let mut known: Vec<(&'static str, String)> = rows
        .into_iter()
        .filter_map(|(label, value)| {
            value
                .filter(|value| !value.is_empty())
                .map(|value| (label, collapse(&clean_text(&value))))
        })
        .collect();
    if doc.scrollback.is_some() {
        known.push(("Source", NO_SESSION_NOTE.to_string()));
    }
    known
}

/// The longest run of backticks in the text.
fn longest_run(text: &str) -> usize {
    text.split(|c: char| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
}

fn fence(text: &str) -> String {
    "`".repeat((longest_run(text) + 1).max(3))
}

/// The title line: the document's title on one line, or `Transcript` when it has none.
fn heading(doc: &TranscriptDoc) -> String {
    let title = collapse(&clean_text(&doc.title));
    if title.is_empty() {
        "Transcript".to_string()
    } else {
        title
    }
}

fn code_span(text: &str) -> String {
    let longest = longest_run(text);
    let ticks = "`".repeat(longest + 1);
    if longest > 0 {
        format!("{ticks} {text} {ticks}")
    } else {
        format!("{ticks}{text}{ticks}")
    }
}

/// Closes a code fence the agent left open, so the rest of the transcript is not drawn as code.
fn close_fences(text: &str) -> String {
    let opened = text
        .split('\n')
        .filter(|line| line.trim_start().starts_with("```"))
        .count();
    if opened % 2 == 1 {
        format!("{text}\n```")
    } else {
        text.to_string()
    }
}

fn quote(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            if line.is_empty() {
                ">".to_string()
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn block(title: &str, body: &str) -> String {
    let mark = fence(body);
    format!("## {title}\n\n{mark}\n{body}\n{mark}")
}

/// Terminal text with the escapes removed, trailing spaces trimmed, and blank lines at either end dropped.
fn trim_scrollback(text: &str) -> String {
    clean_text(text)
        .split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_matches('\n')
        .to_string()
}

fn markdown_turn(turn: &Turn) -> String {
    let heading = match turn.speaker {
        Speaker::User => "User",
        Speaker::Assistant => "Assistant",
    };
    let mut parts = vec![format!("### {heading}")];
    let mut tools: Vec<String> = Vec::new();
    for item in &turn.items {
        match item {
            Entry::Tool { name, arg } => {
                let label = name.replace(['*', '_', '`'], "");
                let arg = if arg.is_empty() {
                    String::new()
                } else {
                    format!(" {}", code_span(arg))
                };
                tools.push(format!("- **{label}**{arg}"));
            }
            Entry::User(text) => {
                flush_tools(&mut parts, &mut tools);
                parts.push(quote(text));
            }
            Entry::Assistant(text) => {
                flush_tools(&mut parts, &mut tools);
                parts.push(close_fences(text));
            }
        }
    }
    flush_tools(&mut parts, &mut tools);
    parts.join("\n\n")
}

fn flush_tools(parts: &mut Vec<String>, tools: &mut Vec<String>) {
    if !tools.is_empty() {
        parts.push(tools.join("\n"));
        tools.clear();
    }
}

/// The Markdown transcript: a title, the header rows, the conversation or terminal text, and the changes.
pub fn render_markdown(doc: &TranscriptDoc) -> String {
    let mut out = vec![format!("# {}", heading(doc))];
    let rows = meta_rows(doc)
        .iter()
        .map(|(label, value)| format!("- **{label}:** {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    out.push(rows);
    if let Some(scrollback) = &doc.scrollback {
        let text = trim_scrollback(scrollback);
        out.push(if text.is_empty() {
            format!("_{EMPTY_NOTE}_")
        } else {
            block("Terminal output", &text)
        });
    } else if doc.entries.is_empty() {
        out.push(format!("_{EMPTY_NOTE}_"));
    } else {
        out.push("## Conversation".to_string());
        out.extend(group_turns(&doc.entries).iter().map(markdown_turn));
    }
    let changes = doc
        .changes
        .as_deref()
        .map(trim_scrollback)
        .unwrap_or_default();
    if !changes.is_empty() {
        out.push(block("Changes", &changes));
    }
    format!("{}\n", out.join("\n\n"))
}

/// Escapes the five characters that matter in HTML text and attribute values.
pub fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn html_turn(turn: &Turn) -> String {
    let (role, label) = match turn.speaker {
        Speaker::User => ("user", "User"),
        Speaker::Assistant => ("assistant", "Assistant"),
    };
    let body = turn
        .items
        .iter()
        .map(|item| match item {
            Entry::Tool { name, arg } => {
                let arg = if arg.is_empty() {
                    String::new()
                } else {
                    format!(" {}", escape_html(arg))
                };
                format!("<p class=\"tool\"><b>{}</b>{arg}</p>", escape_html(name))
            }
            Entry::User(text) | Entry::Assistant(text) => {
                format!("<p class=\"text\">{}</p>", escape_html(text))
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("<section class=\"turn {role}\">\n<h3>{label}</h3>\n{body}\n</section>")
}

/// The HTML transcript: one self-contained page, with every piece of content escaped.
pub fn render_html(doc: &TranscriptDoc) -> String {
    let title = heading(doc);
    let rows = meta_rows(doc)
        .iter()
        .map(|(label, value)| {
            format!(
                "<dt>{}</dt><dd>{}</dd>",
                escape_html(label),
                escape_html(value)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut body: Vec<String> = Vec::new();
    if let Some(scrollback) = &doc.scrollback {
        let text = trim_scrollback(scrollback);
        body.push(if text.is_empty() {
            format!("<p class=\"note\">{EMPTY_NOTE}</p>")
        } else {
            format!(
                "<h2>Terminal output</h2>\n<pre>{}</pre>",
                escape_html(&text)
            )
        });
    } else if doc.entries.is_empty() {
        body.push(format!("<p class=\"note\">{EMPTY_NOTE}</p>"));
    } else {
        body.push("<h2>Conversation</h2>".to_string());
        body.extend(group_turns(&doc.entries).iter().map(html_turn));
    }
    let changes = doc
        .changes
        .as_deref()
        .map(trim_scrollback)
        .unwrap_or_default();
    if !changes.is_empty() {
        body.push(format!(
            "<h2>Changes</h2>\n<pre>{}</pre>",
            escape_html(&changes)
        ));
    }
    let mut page = vec![
        "<!doctype html>".to_string(),
        "<html lang=\"en\">".to_string(),
        "<head>".to_string(),
        "<meta charset=\"utf-8\">".to_string(),
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">".to_string(),
        "<meta name=\"color-scheme\" content=\"light dark\">".to_string(),
        format!("<title>{}</title>", escape_html(&title)),
        format!("<style>\n{HTML_STYLE}\n</style>"),
        "</head>".to_string(),
        "<body>".to_string(),
        "<main>".to_string(),
        format!("<h1>{}</h1>", escape_html(&title)),
        format!("<dl>\n{rows}\n</dl>"),
    ];
    page.extend(body);
    page.extend(["</main>", "</body>", "</html>", ""].map(str::to_string));
    page.join("\n")
}

/// The transcript in the requested format.
pub fn render_transcript(doc: &TranscriptDoc, format: Format) -> String {
    match format {
        Format::Html => render_html(doc),
        Format::Markdown => render_markdown(doc),
    }
}
