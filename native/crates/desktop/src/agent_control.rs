//! `dawsha agent`: an agent in one pane driving the others. The checks, limits, questions and waits are here; the window
//! side that reads screens and types is in `app::agent`.

pub mod approvals;
pub mod args;
pub mod flows;
pub mod folder;
pub mod reply;
pub mod rules;

/// The name a person knows an agent by.
pub fn agent_name(agent: &str) -> &'static str {
    match agent {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "agy" => "Antigravity",
        _ => "an agent",
    }
}
