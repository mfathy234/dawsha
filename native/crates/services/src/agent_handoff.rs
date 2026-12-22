//! What "Send to agent" puts in a session's prompt: the service, its latest log lines with secrets masked, and the question.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::patterns::{strip, ANSI_SGR_RE};
use crate::service_logs::LogRow;

const LINES: usize = 40;
const LINE_CHARS: usize = 400;
const PATH_CHARS: usize = 300;
const MASK: &str = "[masked]";

/// The rules in the order they run; `$n` keeps a part of the match.
const RULES: [(&str, &str); 7] = [
    (r"(?i)\bhttps?://[^\s/@]+:[^\s/@]+@", "https://[masked]@"),
    (r"(?i)\bBearer\s+\S+", "Bearer [masked]"),
    (r"\bBasic\s+[A-Za-z0-9+/=._~-]{8,}", "Basic [masked]"),
    (
        r#"(?i)\b((?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret)["']?)(\s*[:=]\s*)(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|[^\s"'&,}]+)"#,
        "${1}${2}[masked]",
    ),
    (
        r#"(?i)(--(?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret))\s+(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|\S+)"#,
        "${1} [masked]",
    ),
    (r"\bsk-[A-Za-z0-9_-]{16,}", "sk-[masked]"),
    (r"\b[0-9a-fA-F]{24,}\b", "[masked]"),
];

static COMPILED: LazyLock<Option<Vec<(Regex, &'static str)>>> = LazyLock::new(|| {
    RULES
        .iter()
        .map(|(source, with)| Regex::new(source).ok().map(|rule| (rule, *with)))
        .collect()
});
/// A long run of base64 letters; it is a secret when it mixes letters and digits.
static BASE64: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\b[A-Za-z0-9+/]{24,}={0,2}").ok());
static HTTP_ROW: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^\d{2}:\d{2}:\d{2}\.\d{3}\s+(?:INFO|WARN|ERROR)\s+([A-Z-]+)\s+(/\S*)\s+([1-5]\d\d)\s*$",
    )
    .ok()
});

/// Hides obvious secrets. When a rule cannot be built the whole text is hidden, so nothing leaks.
pub fn mask_secrets(text: &str) -> String {
    let (Some(rules), Some(base64)) = (COMPILED.as_ref(), BASE64.as_ref()) else {
        return MASK.to_string();
    };
    let masked = rules.iter().fold(text.to_string(), |text, (rule, with)| {
        rule.replace_all(&text, *with).into_owned()
    });
    base64
        .replace_all(&masked, |found: &Captures<'_>| {
            let run = &found[0];
            if run.chars().any(|c| c.is_ascii_digit())
                && run.chars().any(|c| c.is_ascii_alphabetic())
            {
                MASK.to_string()
            } else {
                run.to_string()
            }
        })
        .into_owned()
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

fn safe_line(line: &str) -> String {
    let plain = strip(&ANSI_SGR_RE, line);
    // Masked before it is cut: a secret cut in half would no longer look like one.
    clip(&mask_secrets(plain.trim_end()), LINE_CHARS)
}

/// A live ASP.NET request line as its method, path and status.
pub fn parse_http_row(message: &str) -> Option<(String, String, u16)> {
    let found = HTTP_ROW.as_ref()?.captures(message)?;
    Some((
        found[1].to_string(),
        found[2].to_string(),
        found[3].parse().ok()?,
    ))
}

fn is_problem(row: &LogRow) -> bool {
    row.level == "error" || row.level == "warn"
}

/// Whether a line offers "Ask agent".
pub fn row_can_ask(row: &LogRow) -> bool {
    is_problem(row) || parse_http_row(&row.message).is_some()
}

/// What the question is about.
#[derive(Debug, Clone, Default)]
pub struct Target<'a> {
    pub service: &'a str,
    pub port: Option<u16>,
    pub container: Option<&'a str>,
    pub project: Option<&'a str>,
}

/// The prompt for the rows on screen, or for one row of them.
pub fn debug_prompt(target: &Target<'_>, rows: &[LogRow], row: Option<&LogRow>) -> String {
    let request = row.and_then(|row| parse_http_row(&row.message));
    let lines: Vec<&str> = match (row, &request) {
        (Some(row), None) => vec![row.message.as_str()],
        _ => {
            let problems: Vec<&str> = rows
                .iter()
                .filter(|row| is_problem(row))
                .map(|row| row.message.as_str())
                .collect();
            if problems.is_empty() {
                rows.iter().map(|row| row.message.as_str()).collect()
            } else {
                problems
            }
        }
    };
    let what = match target.container {
        Some(container) => format!("the container {container}"),
        None => match target.port {
            Some(port) => format!("the service {} on port {port}", target.service),
            None => format!("the service {}", target.service),
        },
    };
    let place = target
        .project
        .map_or(String::new(), |project| format!(" in {project}"));
    let mut out = vec![format!("Help me debug {what}{place}.")];
    if let Some((method, path, status)) = request {
        let path = clip(
            &mask_secrets(&path.split_whitespace().collect::<Vec<_>>().join(" ")),
            PATH_CHARS,
        );
        out.push(String::new());
        out.push(format!("Request: {method} {path} returned {status}."));
    }
    let safe: Vec<String> = lines
        .iter()
        .map(|line| safe_line(line))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let tail = &safe[safe.len().saturating_sub(LINES)..];
    if !tail.is_empty() {
        out.push(String::new());
        out.push(format!(
            "Last {} log {} (secrets masked):",
            tail.len(),
            if tail.len() == 1 { "line" } else { "lines" }
        ));
        out.push("```".to_string());
        out.extend(tail.iter().cloned());
        out.push("```".to_string());
    }
    out.push(String::new());
    out.push(
        "Find the likely cause in this project, point to the code involved, and suggest a fix."
            .to_string(),
    );
    format!("{}\n", out.join("\n"))
}
