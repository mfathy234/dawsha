//! The gate on text a phone types: with a permission prompt or a menu on screen, nothing goes in
//! without the permission that prompt needs, however the keys are split over requests.

use crate::prompt_card::{classify, extract, PromptKind};
use crate::Capabilities;
use dawsha_status::prompt::{parse_menu_prompt, parse_permission_detail};
use dawsha_status::rules::detect_permission_prompt;

/// What the window can see of the session being typed into.
#[derive(Debug, Clone, Copy)]
pub struct SessionScreen<'a> {
    /// The pane's name, used in the sentence a person reads.
    pub label: &'a str,
    /// The agent name the status rules know.
    pub agent: &'a str,
    /// The bottom rows of the live screen.
    pub tail: &'a str,
    /// The status rules say the agent waits for an answer.
    pub blocked: bool,
    /// The pane is scrolled back, so the live screen cannot be read.
    pub scrolled: bool,
}

/// The permission the prompt on screen needs, and why text is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// True when only the commands permission covers it, false for the answers permission.
    pub needs_commands: bool,
    /// The refusal sentence.
    pub reason: String,
}

/// Returns what the session is waiting on, or None when plain text is safe.
pub fn waiting(screen: SessionScreen<'_>) -> Option<Waiting> {
    let prompt = detect_permission_prompt(screen.tail, screen.agent);
    let menu = parse_menu_prompt(screen.tail).is_some();
    if !(screen.blocked || prompt || menu) {
        return None;
    }
    let kind = extract(screen.tail, screen.agent).map_or_else(|| classify(screen.tail), |c| c.kind);
    let tool = parse_permission_detail(screen.tail).tool;
    let needs_commands =
        kind != PromptKind::Other || matches!(tool.as_str(), "Bash" | "Edit" | "Write");
    let label = screen.label;
    let reason = if prompt || screen.blocked {
        format!("{label} is waiting for your approval; answer it first")
    } else {
        format!("{label} is showing a menu; check the pane first")
    };
    Some(Waiting {
        needs_commands,
        reason,
    })
}

/// True for the single keys that pick or cancel an option in a prompt.
pub fn is_approval_answer(data: &str) -> bool {
    matches!(
        data,
        "1" | "2"
            | "3"
            | "4"
            | "5"
            | "6"
            | "7"
            | "8"
            | "9"
            | "y"
            | "n"
            | "Y"
            | "N"
            | "\r"
            | "\n"
            | "\t"
            | "\u{1b}"
            | "\u{3}"
            | "\u{1b}[A"
            | "\u{1b}[B"
            | "\u{1b}[C"
            | "\u{1b}[D"
            | "\u{1b}[Z"
    )
}

/// Decides whether `data` may be typed. `guard_submits` is the person's "don't send text to an
/// agent that is waiting" setting; the permission rule holds with it off.
pub fn check_input(
    screen: SessionScreen<'_>,
    data: &str,
    permissions: Capabilities,
    guard_submits: bool,
) -> Result<(), String> {
    if !permissions.messages {
        return Err("Sending messages is turned off for phones in Dawsha settings.".to_owned());
    }
    if screen.scrolled {
        return Err(format!(
            "{} is scrolled back on the computer; its screen cannot be checked",
            screen.label
        ));
    }
    let Some(waiting) = waiting(screen) else {
        return Ok(());
    };
    let permitted = if waiting.needs_commands {
        permissions.commands
    } else {
        permissions.answers
    };
    let submits = data.contains(['\r', '\n']);
    if !permitted || (guard_submits && submits && !is_approval_answer(data)) {
        return Err(waiting.reason);
    }
    Ok(())
}
