//! The gate on text typed into a session from Dawsha (a Fix CI prompt, a quick reply): a session that is gone, has exited,
//! waits for an approval, or shows a menu refuses it, with the sentence the person reads. Pure, so the rule is tested alone.

use dawsha_status::prompt::parse_menu_prompt;
use dawsha_status::rules::detect_permission_prompt;

/// The sentence for a session that is gone, from the window's own check.
pub const GONE: &str = "That session is gone.";

/// Why a session refuses typed text, or None when the text may go in. A plain shell never refuses.
pub fn refusal(
    label: &str,
    agent: &str,
    exited: bool,
    waiting: bool,
    tail: &str,
) -> Option<String> {
    if exited {
        return Some(format!("{label} has exited."));
    }
    if agent == "shell" {
        return None;
    }
    if waiting || detect_permission_prompt(tail, agent) {
        return Some(format!(
            "{label} is waiting for your approval; answer it first"
        ));
    }
    if parse_menu_prompt(tail).is_some() {
        return Some(format!("{label} is showing a menu; check the pane first"));
    }
    None
}
