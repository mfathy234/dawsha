//! Worker presets: each provider has an implementer and a reviewer, models must fit their provider, and a team must be able to make the change.

use dawsha_missions::model::Worker;
use dawsha_missions::workers::{model_fits, resolve_workers};

fn w(id: &str, provider: &str) -> Worker {
    Worker {
        id: id.into(),
        provider: provider.into(),
        model: None,
    }
}

#[test]
fn takes_the_model_from_the_preset_not_the_request() {
    let requested = [
        Worker {
            id: "claude-implementer".into(),
            provider: "claude".into(),
            model: Some("haiku".into()),
        },
        w("claude-reviewer", "claude"),
    ];
    let chosen = resolve_workers(&requested, false).expect("team resolves");
    assert_eq!(chosen[0].model.as_deref(), Some("sonnet"));
}

#[test]
fn refuses_unknown_workers_and_a_team_with_nobody_to_implement() {
    assert!(resolve_workers(&[w("maya", "claude")], false)
        .unwrap_err()
        .contains("list"));
    let no_implementer = [w("claude-reviewer", "claude"), w("codex-reviewer", "codex")];
    assert!(resolve_workers(&no_implementer, true)
        .unwrap_err()
        .contains("changes"));
}

#[test]
fn model_names_must_be_safe_and_fit_the_provider() {
    assert!(model_fits("claude", "claude-sonnet-4-5"));
    assert!(model_fits("claude", "opus"));
    assert!(!model_fits("claude", ""));
    assert!(model_fits("codex", ""));
    assert!(!model_fits("claude", "sonnet; rm -rf"));
    assert!(!model_fits("claude", "gpt-4"));
}
