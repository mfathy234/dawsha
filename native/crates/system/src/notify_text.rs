//! Notification wording: the asking line, the reply snippet, toast title, body, attribution and toast XML.

use crate::notification_request::NotificationAction;

const MAX_LINE: usize = 140;
const WAITING_LINE: &str = "Waiting for your approval";
const FINISHED_LINE: &str = "Finished and waiting for you.";

/// Display data for a notification toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationText {
    /// The one-line title, such as "Build needs you".
    pub title: String,
    /// The body, at most 140 characters.
    pub body: String,
    /// The small grey line with the project and the agent.
    pub attribution: String,
}

/// The tool and target of a parsed permission prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionDetail {
    /// The tool name as the prompt shows it, such as "Bash".
    pub tool: String,
    /// What the tool would act on, such as a command or a path.
    pub target: String,
}

/// One line that says what a waiting agent is asking for.
pub fn asking_line(detail: Option<&PermissionDetail>) -> String {
    let Some(detail) = detail else {
        return WAITING_LINE.into();
    };
    let target = one_line(&detail.target);
    if target.is_empty() {
        return WAITING_LINE.into();
    }
    let text = match verb(&detail.tool) {
        Some(verb) => format!("Wants to {verb} {target}"),
        None => format!("Wants to use {}: {target}", detail.tool),
    };
    clip(&text)
}

/// Whether a toast says all of `command`: one line, short enough not to be cut.
pub fn toast_shows_whole(command: &str) -> bool {
    let detail = PermissionDetail {
        tool: "Bash".into(),
        target: command.into(),
    };
    !command.contains(['\n', '\r'])
        && asking_line(Some(&detail)) == format!("Wants to run {}", one_line(command))
}

fn verb(tool: &str) -> Option<&'static str> {
    match tool {
        "Bash" => Some("run"),
        "Edit" | "MultiEdit" => Some("edit"),
        "Write" => Some("write"),
        "Read" => Some("read"),
        _ => None,
    }
}

/// The end of a reply as plain text: the last two non-empty lines, with markdown marks removed.
pub fn reply_snippet(reply: &str) -> Option<String> {
    let lines: Vec<String> = reply
        .split('\n')
        .map(plain_line)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let start = lines.len().saturating_sub(2);
    let text = one_line(
        &lines
            .iter()
            .skip(start)
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
    );
    if text.chars().count() <= MAX_LINE {
        return Some(text);
    }
    let count = text.chars().count();
    let tail: String = text
        .chars()
        .skip(count.saturating_sub(MAX_LINE - 1))
        .collect();
    Some(format!("…{}", tail.trim_start()))
}

/// Removes one leading block marker, then every bold, underline and code mark, as the Dawsha 1 regex does.
fn plain_line(line: &str) -> String {
    let rest = if line.starts_with("**") || line.starts_with("__") || line.starts_with('`') {
        line
    } else {
        strip_block_marker(line)
    };
    rest.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_owned()
}

fn strip_block_marker(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix('#') {
        return rest.trim_start_matches('#').trim_start();
    }
    if let Some(rest) = line.strip_prefix('>') {
        return rest.trim_start();
    }
    for bullet in ['-', '*', '+'] {
        if let Some(rest) = line.strip_prefix(bullet) {
            if rest.starts_with(char::is_whitespace) {
                return rest.trim_start();
            }
        }
    }
    let digits = line
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map_or(line.len(), |(index, _)| index);
    if digits > 0 {
        if let Some(rest) = line.get(digits..).and_then(|r| r.strip_prefix('.')) {
            if rest.starts_with(char::is_whitespace) {
                return rest.trim_start();
            }
        }
    }
    line
}

/// The small grey line under a toast: the project, then the agent. Empty project names are left out.
pub fn notify_attribution(project: Option<&str>, agent: &str) -> String {
    project
        .filter(|name| !name.is_empty())
        .into_iter()
        .chain(std::iter::once(agent_label(agent)))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Dawsha 1's name for an agent in notifications.
pub fn agent_label(agent: &str) -> &str {
    match agent {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "agy" => "Antigravity",
        "shell" => "Shell",
        other => other,
    }
}

/// Title, body and attribution for a session that needs the user or has finished.
pub fn notify_text(
    title: &str,
    needs: bool,
    project: Option<&str>,
    agent: &str,
    detail: Option<&PermissionDetail>,
    reply: Option<&str>,
) -> NotificationText {
    let attribution = notify_attribution(project, agent);
    if needs {
        return NotificationText {
            title: format!("{title} needs you"),
            body: asking_line(detail),
            attribution,
        };
    }
    NotificationText {
        title: format!("{title} is done"),
        body: reply
            .and_then(reply_snippet)
            .unwrap_or_else(|| FINISHED_LINE.into()),
        attribution,
    }
}

/// Everything a Windows toast is built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastContent {
    pub title: String,
    pub body: String,
    pub attribution: Option<String>,
    pub silent: bool,
    pub actions: Vec<NotificationAction>,
}

/// A Windows toast: a one-line title, up to two lines of body, the attribution, optional protocol actions and sound.
pub fn toast_xml(content: &ToastContent) -> String {
    let attribution = content
        .attribution
        .as_deref()
        .filter(|text| !text.is_empty())
        .map(|text| {
            format!(
                "<text placement=\"attribution\">{}</text>",
                escape_xml(text)
            )
        })
        .unwrap_or_default();
    let actions = if content.actions.is_empty() {
        String::new()
    } else {
        let items: String = content
            .actions
            .iter()
            .map(|action| {
                format!(
                    "<action content=\"{}\" arguments=\"{}\" activationType=\"protocol\"/>",
                    escape_xml(&action.content),
                    escape_xml(&action.arguments)
                )
            })
            .collect();
        format!("<actions>{items}</actions>")
    };
    let audio = if content.silent {
        "<audio silent=\"true\"/>"
    } else {
        "<audio src=\"ms-winsoundevent:Notification.Default\"/>"
    };
    [
        "<toast activationType=\"foreground\" launch=\"dawsha\">".to_owned(),
        "<visual><binding template=\"ToastGeneric\">".to_owned(),
        format!(
            "<text hint-maxLines=\"1\">{}</text>",
            escape_xml(&content.title)
        ),
        format!("<text>{}</text>", escape_xml(&content.body)),
        attribution,
        "</binding></visual>".to_owned(),
        actions,
        audio.to_owned(),
        "</toast>".to_owned(),
    ]
    .concat()
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(text: &str) -> String {
    if text.chars().count() <= MAX_LINE {
        return text.to_owned();
    }
    format!(
        "{}…",
        text.chars()
            .take(MAX_LINE - 1)
            .collect::<String>()
            .trim_end()
    )
}
