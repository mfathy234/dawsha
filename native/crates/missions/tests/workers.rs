//! Worker presets: each provider has an implementer and a reviewer, models must fit their provider, and a team must be able to make the change.

use dawsha_missions::model::Worker;
use dawsha_missions::workers::{model_fits, resolve_workers, worker_preset, MISSION_WORKERS};

fn w(id: &str, provider: &str) -> Worker {
    Worker {
        id: id.into(),
        provider: provider.into(),
        model: None,
    }
}

#[test]
fn has_an_implementer_and_a_reviewer_for_each_provider() {
    use dawsha_missions::workers::Role;
    for provider in ["claude", "codex"] {
        let mut roles: Vec<&str> = MISSION_WORKERS
            .iter()
            .filter(|p| p.provider == provider)
            .map(|p| match p.role {
                Role::Implement => "implement",
                Role::Review => "review",
            })
            .collect();
        roles.sort();
        assert_eq!(roles, ["implement", "review"]);
    }
    let mut ids: Vec<&str> = MISSION_WORKERS.iter().map(|p| p.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), MISSION_WORKERS.len());
}

#[test]
fn only_gives_each_preset_a_model_its_provider_accepts() {
    for p in MISSION_WORKERS.iter() {
        assert!(
            model_fits(p.provider, p.model),
            "{} model {:?}",
            p.id,
            p.model
        );
    }
}

#[test]
fn finds_a_preset_by_id_and_provider() {
    assert!(worker_preset("codex-reviewer", Some("codex")).is_some());
    assert!(worker_preset("codex-reviewer", Some("claude")).is_none());
    assert!(worker_preset("nobody", None).is_none());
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
fn needs_the_implementer_on_the_primary_provider_unless_switching_is_allowed() {
    let team = [
        w("claude-reviewer", "claude"),
        w("codex-implementer", "codex"),
    ];
    assert!(resolve_workers(&team, false)
        .unwrap_err()
        .contains("primary provider"));
    assert_eq!(
        resolve_workers(&team, true)
            .expect("switching allowed")
            .len(),
        2
    );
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
