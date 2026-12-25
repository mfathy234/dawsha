//! Claude Code's screen while hooks run, as version 2.1.358 draws it.

use dawsha_status::rules::{activity_state, DetectionOptions, RuleState, Screen};

fn state(spinner: &str, footer: &str) -> Option<RuleState> {
    let line = "─".repeat(40);
    let text = format!(
        "● Sleeping 5 seconds\n  ⎿  $ sleep 5\n\n{spinner}\n  ⎿  ◼ Read note.txt\n     ◻ Read names.txt\n\n{line}\n❯ \n{line}\n  ● main          ✻ claude  Haiku 4.5\n{footer}"
    );
    activity_state("claude", Screen::new(&text), &DetectionOptions::default())
}

#[test]
fn an_agent_whose_hooks_run_is_working() {
    let hooks =
        "✽ Reading note.txt… (running PreToolUse hooks… 7/8 · 9s · ↓ 876 tokens · thinking)";
    let working = Some(RuleState::Working);
    assert_eq!(state(hooks, "  ? for shortcuts"), working);
    let footer = "  ⏸ manual mode on · esc to interrupt · ctrl+t to hide tasks";
    assert_eq!(state("", footer), working);
    let done = "✻ Cooked for 48s · done 1:17 AM";
    assert_ne!(
        state(done, "  ⏸ manual mode on · ctrl+t to hide tasks"),
        working
    );
}
