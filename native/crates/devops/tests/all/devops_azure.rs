//! Azure DevOps provider through a fake az and a fake HTTP sender: credentials, pull requests, diffs, threads, work items, deployments and reruns.

use crate::support::{
    body_json, endpoint_of, has_arg, json_reply, path_of, query_param, FakeHttp, ScriptedCli,
};
use dawsha_devops::azure::AzureProvider;
use dawsha_devops::azure_cli::AzureCredentials;
use dawsha_devops::model::{
    AccountState, LineAnchor, LineComment, PipelineStatus, ReviewFile, ReviewVote, ReviewerVote,
    Side,
};
use dawsha_devops::provider::DevopsProvider;
use dawsha_devops::remote::AzureRemote;
use dawsha_devops::transport::{CliCall, CliReply, HttpReply, HttpRequest};
use serde_json::{json, Value};

const AZURE: &str = include_str!("../fixtures/devops/azure.json");

fn fixture() -> Value {
    serde_json::from_str(AZURE).unwrap_or(Value::Null)
}

fn remote() -> AzureRemote {
    AzureRemote {
        host: "dev.azure.com".into(),
        org: "team".into(),
        project: "Project One".into(),
        repo: "App".into(),
    }
}

fn provider<'a>(
    cli: &'a ScriptedCli,
    http: &'a FakeHttp,
    credentials: &'a AzureCredentials,
    token: Option<&str>,
) -> AzureProvider<'a> {
    AzureProvider::new(remote(), cli, http, token.map(str::to_owned), credentials)
}

fn token_runner() -> ScriptedCli {
    ScriptedCli::new(|call: &CliCall<'_>| {
        let stdout = if has_arg(call.args, "get-access-token") {
            "fixture-token"
        } else {
            "sam@example.com"
        };
        CliReply {
            ok: true,
            missing: false,
            stdout: stdout.into(),
            message: String::new(),
        }
    })
}

#[test]
fn caches_az_credentials_and_sends_review_votes_to_the_authenticated_reviewer() {
    let cli = token_runner();
    let credentials = AzureCredentials::new();
    let mut pulls = fixture()["pulls"].clone();
    if let Some(reviewers) = pulls["value"][0]["reviewers"].as_array_mut() {
        reviewers.push(json!({ "id": "maya-id", "displayName": "Maya", "vote": -5 }));
    }
    let http = FakeHttp::new(move |request: &HttpRequest| {
        let endpoint = endpoint_of(&request.url);
        let value = match endpoint.as_str() {
            "connectionData" => fixture()["connection"].clone(),
            "pullRequests" => pulls.clone(),
            "threads" => fixture()["threads"].clone(),
            "statuses" => fixture()["statuses"].clone(),
            "App" => json!({ "id": "repo-guid" }),
            _ => json!({ "value": [] }),
        };
        json_reply(200, value)
    });
    let azure = provider(&cli, &http, &credentials, None);
    let status = azure.status();
    assert_eq!(status.state, AccountState::Connected);
    assert_eq!(status.account.as_deref(), Some("Sam"));

    let prs = azure.list_my_pull_requests().unwrap_or_default();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].id, 42);
    assert!(!prs[0].is_mine);
    assert!(prs[0].waiting_on_me);
    assert_eq!(prs[0].pipeline, PipelineStatus::Failed);
    assert_eq!(prs[0].new_comments, 1);
    assert_eq!(prs[0].reviewers.len(), 2);
    assert_eq!(prs[0].reviewers[0].name, "Sam");
    assert!(prs[0].reviewers[0].is_me);
    assert_eq!(prs[0].reviewers[0].vote, ReviewerVote::Waiting);
    assert_eq!(prs[0].reviewers[1].vote, ReviewerVote::WaitingForAuthor);

    let builds = http
        .requests
        .borrow()
        .iter()
        .find(|request| request.url.contains("/build/builds"))
        .map(|request| request.url.clone())
        .unwrap_or_default();
    assert_eq!(
        query_param(&builds, "repositoryId").as_deref(),
        Some("repo-guid")
    );
    assert_eq!(
        query_param(&builds, "repositoryType").as_deref(),
        Some("TfsGit")
    );

    assert!(azure
        .submit_review(42, ReviewVote::RequestChanges, "", &[], None)
        .is_ok());
    let last = http.requests.borrow().last().cloned();
    let last = last.unwrap_or_default();
    assert!(path_of(&last.url).ends_with("/reviewers/sam-id"));
    assert_eq!(last.method, "PUT");
    assert_eq!(last.body.as_deref(), Some("{\"vote\":-10}"));
    assert_eq!(cli.programs_run(), 1);
    let connection = http
        .requests
        .borrow()
        .iter()
        .find(|request| request.url.contains("/connectionData"))
        .map(|request| request.url.clone())
        .unwrap_or_default();
    assert_eq!(
        query_param(&connection, "api-version").as_deref(),
        Some("7.1-preview")
    );
}

#[test]
fn reads_deployments_with_one_build_request_per_environment_and_skips_builds_that_are_gone() {
    let http = FakeHttp::new(|request: &HttpRequest| {
        let endpoint = endpoint_of(&request.url);
        let value = match endpoint.as_str() {
            "environments" => json!({ "value": [{ "id": 7, "name": "Dev" }] }),
            "environmentdeploymentrecords" => json!({ "value": [
                { "owner": { "id": 11 }, "result": "succeeded" },
                { "owner": { "id": 12 }, "result": "succeeded" },
                { "owner": { "id": 13 }, "result": "failed" }
            ] }),
            "builds" => {
                json!({ "value": [{ "id": 12, "sourceBranch": "refs/heads/develop", "repository": { "id": "repo-guid" } }] })
            }
            "App" => json!({ "id": "repo-guid" }),
            _ => json!({ "value": [] }),
        };
        json_reply(200, value)
    });
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let deployments = azure.deployments().unwrap_or_default();
    assert_eq!(deployments.len(), 1);
    assert_eq!(deployments[0].environment, "Dev");
    assert_eq!(deployments[0].branch, "develop");
    assert_eq!(deployments[0].status, "succeeded");
    let builds: Vec<String> = http
        .requests
        .borrow()
        .iter()
        .filter(|request| request.url.contains("/build/builds"))
        .map(|request| request.url.clone())
        .collect();
    assert_eq!(builds.len(), 1);
    assert_eq!(
        query_param(&builds[0], "buildIds").as_deref(),
        Some("11,12")
    );
}

#[test]
fn shapes_file_blobs_into_hunks_reads_work_item_criteria_and_anchors_new_threads() {
    let http = FakeHttp::new(|request: &HttpRequest| {
        let fixture = fixture();
        let value = match endpoint_of(&request.url).as_str() {
            "connectionData" => fixture["connection"].clone(),
            "42" => fixture["pulls"]["value"][0].clone(),
            "threads" => fixture["threads"].clone(),
            "statuses" => fixture["statuses"].clone(),
            "iterations" => fixture["iterations"].clone(),
            "changes" => fixture["changes"].clone(),
            "items" => {
                let version =
                    query_param(&request.url, "versionDescriptor.version").unwrap_or_default();
                if version.starts_with('a') {
                    fixture["after"].clone()
                } else {
                    fixture["before"].clone()
                }
            }
            "19" => fixture["item"].clone(),
            "workitems" => json!({ "value": [] }),
            _ => json!({ "value": [] }),
        };
        json_reply(200, value)
    });
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let pull = azure.get_pull_request(42, true);
    let pull = match pull {
        Ok(pull) => pull,
        Err(error) => panic!("detail failed: {error}"),
    };
    assert_eq!(
        pull.files,
        vec![ReviewFile {
            path: "src/app.ts".into(),
            patch:
                "@@ -1,4 +1,4 @@\n first\n second\n third\n-return randomId()\n+return request.id"
                    .into(),
            too_large: false,
        }]
    );
    assert_eq!(
        pull.threads[0].anchor.as_ref().map(|a| (a.line, a.side)),
        Some((4, Side::Right))
    );

    let item = azure.get_work_item(19);
    assert_eq!(
        item.as_ref().map(|i| i.description.clone()).ok().as_deref(),
        Some("Fix the retry case.")
    );
    assert_eq!(
        item.map(|i| i.criteria).ok().as_deref(),
        Some("- Reuse the key.")
    );

    let anchor = LineAnchor {
        path: "src/app.ts".into(),
        line: 4,
        side: Side::Left,
    };
    assert!(azure
        .create_thread(42, Some(&anchor), "Why change the key?")
        .is_ok());
    let body = http
        .requests
        .borrow()
        .last()
        .map(body_json)
        .unwrap_or(Value::Null);
    assert_eq!(body["threadContext"]["filePath"], "/src/app.ts");
    assert_eq!(body["threadContext"]["leftFileStart"]["line"], 4);
    assert_eq!(body["comments"][0]["content"], "Why change the key?");
}

#[test]
fn queues_an_azure_rerun_for_the_current_pr_source_commit_and_merge_ref() {
    let http = FakeHttp::new(|request: &HttpRequest| {
        if request.method == "POST" {
            return HttpReply {
                status: 204,
                body: String::new(),
            };
        }
        match endpoint_of(&request.url).as_str() {
            "App" => json_reply(200, json!({ "id": "repo-guid" })),
            "42" => json_reply(200, fixture()["pulls"]["value"][0].clone()),
            _ => json_reply(
                200,
                json!({ "value": [{ "id": 13, "definition": { "id": 4 }, "status": "completed", "sourceBranch": "old-ref", "sourceVersion": "old-commit" }] }),
            ),
        }
    });
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    assert!(azure.rerun_pipeline(42, "13").is_ok());
    let post = http.requests.borrow().last().cloned().unwrap_or_default();
    let body = body_json(&post);
    assert_eq!(body["sourceBranch"], "refs/pull/42/merge");
    assert_eq!(
        body["sourceVersion"],
        fixture()["pulls"]["value"][0]["lastMergeSourceCommit"]["commitId"]
    );
}

#[test]
fn a_moved_head_is_refused_before_any_comment_is_posted() {
    let http =
        FakeHttp::new(|_: &HttpRequest| json_reply(200, fixture()["pulls"]["value"][0].clone()));
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let comment = LineComment {
        anchor: LineAnchor {
            path: "src/app.ts".into(),
            line: 4,
            side: Side::Right,
        },
        text: "Why?".into(),
    };
    let result = azure.submit_review(42, ReviewVote::Comment, "", &[comment], Some("cccc"));
    assert_eq!(
        result.err().map(|e| e.message),
        Some("The PR changed. Check the new diff before submitting line comments.".to_owned())
    );
    assert!(http
        .requests
        .borrow()
        .iter()
        .all(|request| request.method == "GET"));
}
