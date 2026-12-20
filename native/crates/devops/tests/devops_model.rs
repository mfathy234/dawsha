//! Shared DevOps helpers: criteria, closing keywords, Azure artifact links, HTML to text, encoding, votes, statuses and notices.

use dawsha_devops::azure::normalize_vote;
use dawsha_devops::azure_items::plain_text;
use dawsha_devops::links::{closing_issue_numbers, pull_request_ids_from_relations, Relation};
use dawsha_devops::model::{
    actionable_thread, branch_name, criteria_from_body, summary_status, AccountState,
    PipelineStatus, ProviderKind,
};
use dawsha_devops::provider::{encode_component, unavailable_note, DevopsError};

#[test]
fn reads_the_acceptance_criteria_section_up_to_the_next_heading() {
    let body = "Intro\n\n## Acceptance criteria\n- one\n- two\n\n## Notes\nlater";
    assert_eq!(criteria_from_body(body), "- one\n- two");
    assert_eq!(
        criteria_from_body("### acceptance criteria:\nfirst"),
        "first"
    );
    assert_eq!(criteria_from_body("No section here"), "");
}

#[test]
fn finds_closing_keywords_once_each_and_skips_words_that_only_end_with_them() {
    assert_eq!(
        closing_issue_numbers("Fixes #7 and closes #8, Resolves: #9. Closes #8 xfixes #3 fixes#4"),
        vec![7, 8, 9]
    );
    assert_eq!(closing_issue_numbers(""), Vec::<u64>::new());
}

#[test]
fn reads_only_azure_artifact_links_for_pull_requests() {
    let relations = vec![
        Relation {
            rel: Some("ArtifactLink".into()),
            url: Some("vstfs:///Git/PullRequestId/p1%2Fr1%2F42".into()),
        },
        Relation {
            rel: Some("ArtifactLink".into()),
            url: Some("vstfs:///Git/PullRequestId/p1%2Fr1%2F42".into()),
        },
        Relation {
            rel: Some("Hyperlink".into()),
            url: Some("vstfs:///Git/PullRequestId/p1%2Fr1%2F99".into()),
        },
        Relation {
            rel: Some("ArtifactLink".into()),
            url: Some("vstfs:///Git/Commit/p1%2Fr1%2Fabc".into()),
        },
    ];
    assert_eq!(pull_request_ids_from_relations(&relations), vec![42]);
}

#[test]
fn turns_azure_html_into_plain_text_with_list_dashes() {
    assert_eq!(
        plain_text("<div>Fix the retry case.</div>"),
        "Fix the retry case."
    );
    assert_eq!(
        plain_text("<ul><li>Reuse the key.</li></ul>"),
        "- Reuse the key."
    );
    assert_eq!(
        plain_text("a&amp;b &lt;tag&gt; &#39;q&#39; &nbsp;x"),
        "a&b <tag> 'q' x"
    );
    assert_eq!(plain_text("<p>one</p><p>two</p>"), "one\ntwo");
}

#[test]
fn encodes_like_encode_uri_component() {
    assert_eq!(encode_component("Project One/x"), "Project%20One%2Fx");
    assert_eq!(encode_component("a'b(c)!~*-_."), "a'b(c)!~*-_.");
    assert_eq!(encode_component("ü"), "%C3%BC");
}

#[test]
fn maps_azure_votes_to_reviewer_states() {
    use dawsha_devops::model::ReviewerVote;
    assert_eq!(normalize_vote(10), ReviewerVote::Approve);
    assert_eq!(normalize_vote(5), ReviewerVote::Approve);
    assert_eq!(normalize_vote(-5), ReviewerVote::WaitingForAuthor);
    assert_eq!(normalize_vote(-10), ReviewerVote::RequestChanges);
    assert_eq!(normalize_vote(0), ReviewerVote::Waiting);
}

#[test]
fn a_failure_outranks_running_and_passed_when_summarising_pipelines() {
    assert_eq!(
        summary_status(&[PipelineStatus::Passed, PipelineStatus::Failed]),
        PipelineStatus::Failed
    );
    assert_eq!(
        summary_status(&[PipelineStatus::Running, PipelineStatus::Passed]),
        PipelineStatus::Running
    );
    assert_eq!(
        summary_status(&[PipelineStatus::Passed]),
        PipelineStatus::Passed
    );
    assert_eq!(summary_status(&[]), PipelineStatus::Unknown);
}

#[test]
fn github_summary_ids_are_not_review_threads() {
    assert!(!actionable_thread(ProviderKind::Github, "issue-3"));
    assert!(!actionable_thread(ProviderKind::Github, "review-12"));
    assert!(actionable_thread(ProviderKind::Github, "PRRT_7"));
    assert!(actionable_thread(ProviderKind::Azure, "7"));
    assert!(!actionable_thread(ProviderKind::Azure, ""));
}

#[test]
fn strips_the_refs_heads_prefix_from_branches() {
    assert_eq!(branch_name("refs/heads/fix/retry"), "fix/retry");
    assert_eq!(branch_name("main"), "main");
}

#[test]
fn explains_a_section_that_could_not_be_read() {
    let denied = DevopsError::new(AccountState::MissingPermission, "denied");
    assert_eq!(
        unavailable_note(&denied, "Builds", "Build read"),
        "Builds unavailable. Missing Build read permission."
    );
    let other = DevopsError::unavailable("broken");
    assert_eq!(
        unavailable_note(&other, "Builds", "Build read"),
        "Builds unavailable. Check Connected accounts and try again."
    );
}
