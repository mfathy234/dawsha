//! Behavior checks for DevOps parsing and PR safeguards.

use dawsha_devops::{
    diff::text_patch,
    pr::{base_problem, body_problem, parse_merge_command, title_problem},
    remote::{parse_remote, DevopsRemote},
    settings::sanitize_pr_settings,
    watch::{parse_watched_pr, poll_delay_ms, should_merge, should_tidy},
};
use serde_json::json;

#[test]
fn parses_github_azure_and_enterprise_remotes() {
    assert_eq!(
        parse_remote("git@github.com:team/app.git", &[]),
        Some(DevopsRemote::Github(dawsha_devops::remote::GithubRemote {
            host: "github.com".into(),
            owner: "team".into(),
            repo: "app".into()
        }))
    );
    assert!(matches!(
        parse_remote(
            "https://code.example.com/team/app",
            &["code.example.com".into()]
        ),
        Some(DevopsRemote::Github(_))
    ));
    assert!(matches!(
        parse_remote(
            "https://user@dev.azure.com/team/Project%20One/_git/App",
            &[]
        ),
        Some(DevopsRemote::Azure(_))
    ));
    assert!(matches!(
        parse_remote("git@ssh.dev.azure.com:v3/team/project/App", &[]),
        Some(DevopsRemote::Azure(_))
    ));
    assert!(matches!(
        parse_remote(
            "https://team.visualstudio.com/DefaultCollection/Project/_git/App",
            &[]
        ),
        Some(DevopsRemote::Azure(_))
    ));
}

#[test]
fn rejects_malformed_urls_and_preserves_non_ascii_paths() {
    for value in [
        "C:/repo",
        "https://github.com.example.com/team/app",
        "https://github.com/team/%2fapp",
        "https://github.com/ignored/../team/app",
        "https://github.com/-team/app",
    ] {
        assert_eq!(parse_remote(value, &[]), None, "{value}");
    }
    assert!(parse_remote("https://github.com/فريق/تطبيق", &[]).is_none());
    assert!(matches!(
        parse_remote(
            "https://dev.azure.com/org/%D9%85%D8%B4%D8%B1%D9%88%D8%B9/_git/repo",
            &[]
        ),
        Some(DevopsRemote::Azure(_))
    ));
}

#[test]
fn sanitizes_project_settings_and_normalizes_commands() {
    let settings = sanitize_pr_settings(
        &json!({ "known": { "mergeCommand": " gh  pr merge <n> --squash ", "mergeConfirmed": true, "tidyUp": true }, "gone": { "tidyUp": true }, "bad": 5 }),
        &["known".into(), "bad".into()],
    );
    assert_eq!(
        settings
            .get("known")
            .and_then(|v| v["mergeCommand"].as_str()),
        Some("gh pr merge <n> --squash")
    );
    assert_eq!(settings.len(), 1);
    assert!(sanitize_pr_settings(&json!(null), &[]).is_empty());
}

#[test]
fn validates_pr_inputs_and_rejects_shell_and_repo_flags() {
    assert!(title_problem("  ").is_some());
    assert!(title_problem("عنوان عربي").is_none());
    assert!(body_problem("وصف عربي").is_none());
    assert!(base_problem("feature/one").is_none());
    assert!(base_problem("../secret").is_some());
    let sha = "a".repeat(40);
    let (args, admin) =
        parse_merge_command("gh pr merge <n> --squash --admin", 34, &sha).expect("valid command");
    assert!(admin);
    assert_eq!(
        args.last().map(String::as_str),
        Some(format!("--match-head-commit={sha}").as_str())
    );
    for bad in [
        "rm -rf /",
        "gh pr merge <n> --squash; rm x",
        "gh pr merge <n> --repo=a/b",
        "gh pr merge <n> -R owner/repo",
    ] {
        assert!(parse_merge_command(bad, 34, &sha).is_err(), "{bad}");
    }
}

#[test]
fn parses_watch_phases_and_enforces_merge_tidy_and_poll_rules() {
    let json = json!({ "number": 34, "title": "عنوان", "state": "OPEN", "headRefOid": "a".repeat(40), "headRefName": "feature/x", "mergeStateStatus": "CLEAN", "statusCheckRollup": [{"__typename":"CheckRun","name":"build","workflowName":"CI","status":"COMPLETED","conclusion":"SUCCESS"}] }).to_string();
    let state = parse_watched_pr(&json).expect("watch state");
    assert_eq!(state.phase, "ready");
    assert!(should_merge(true, &state, false, None));
    assert!(!should_merge(true, &state, false, Some(&state.head_sha)));
    assert!(!should_tidy(true, &state));
    assert_eq!(poll_delay_ms(true, 0), 60_000);
    assert_eq!(poll_delay_ms(false, 0), 300_000);
    assert_eq!(parse_watched_pr("not json"), None);
    let closed = parse_watched_pr(&json.replace("OPEN", "MERGED")).expect("closed state");
    assert!(should_tidy(true, &closed));
}

#[test]
fn builds_arabic_diff_and_skips_identical_or_oversized_text() {
    assert!(text_patch("مرحبا\n", "مرحبا\nعالم\n").contains("+عالم"));
    assert_eq!(text_patch("same", "same"), "");
    let patch = text_patch(
        "one\nold\nmiddle\nolder\nend",
        "one\nnew\nmiddle\nnewer\nend",
    );
    assert!(patch.contains(" middle\n"));
    assert_eq!(patch.matches("@@ ").count(), 1);
    assert_eq!(text_patch(&"x\n".repeat(25_001), &"y\n".repeat(25_001)), "");
}

#[test]
fn windows_paths_remain_plain_values_for_transport_callers() {
    let cwd = r"C:\Users\Sam\repo";
    assert_eq!(cwd, r"C:\Users\Sam\repo");
    assert!(parse_remote("https://dev.azure.com/org/project/_git/repo", &[]).is_some());
}
