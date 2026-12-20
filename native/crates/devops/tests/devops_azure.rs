//! Azure DevOps provider through a fake az and a fake HTTP sender: credentials, pull requests, diffs, threads, work items, deployments and reruns.

mod support;

use dawsha_devops::azure::AzureProvider;
use dawsha_devops::azure_cli::AzureCredentials;
use dawsha_devops::model::{
    AccountState, BoardScope, LineAnchor, LineComment, PipelineStatus, ProviderKind, ReviewFile,
    ReviewVote, ReviewerVote, Side,
};
use dawsha_devops::provider::DevopsProvider;
use dawsha_devops::remote::AzureRemote;
use dawsha_devops::transport::{CliCall, CliReply, HttpReply, HttpRequest};
use serde_json::{json, Value};
use support::{
    body_json, endpoint_of, has_arg, json_reply, path_of, query_param, FakeHttp, ScriptedCli,
};

const AZURE: &str = include_str!("fixtures/devops/azure.json");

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

fn empty_list() -> HttpReply {
    json_reply(200, json!({ "value": [] }))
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
fn targets_pr_level_replies_and_resolutions_without_fetching_diff_data() {
    let discussion = {
        let mut thread = fixture()["threads"]["value"][0].clone();
        thread["threadContext"] = Value::Null;
        thread
    };
    let shared = discussion.clone();
    let http = FakeHttp::new(move |request: &HttpRequest| {
        if request.method != "GET" {
            return HttpReply {
                status: 204,
                body: String::new(),
            };
        }
        let path = path_of(&request.url);
        if path.ends_with("/threads") {
            json_reply(200, json!({ "value": [shared.clone()] }))
        } else if path.ends_with("/threads/7") {
            json_reply(200, shared.clone())
        } else {
            json_reply(500, json!({}))
        }
    });
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    assert!(dawsha_devops::runtime::apply_action(
        &azure,
        42,
        &dawsha_devops::runtime::DevopsAction::Reply {
            thread_id: "7".into(),
            text: "Thanks".into()
        },
    )
    .is_ok());
    assert!(dawsha_devops::runtime::apply_action(
        &azure,
        42,
        &dawsha_devops::runtime::DevopsAction::Resolve {
            thread_id: "7".into()
        }
    )
    .is_ok());
    let threads = azure.list_threads(42).unwrap_or_default();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, "7");
    assert_eq!(threads[0].anchor, None);
    let sequence: Vec<(String, String)> = http
        .requests
        .borrow()
        .iter()
        .map(|request| {
            (
                path_of(&request.url)
                    .split("/pullRequests/42/")
                    .nth(1)
                    .unwrap_or("")
                    .to_owned(),
                request.method.clone(),
            )
        })
        .collect();
    assert_eq!(
        sequence,
        vec![
            ("threads/7".to_owned(), "GET".to_owned()),
            ("threads/7/comments".to_owned(), "POST".to_owned()),
            ("threads/7".to_owned(), "GET".to_owned()),
            ("threads/7".to_owned(), "PATCH".to_owned()),
            ("threads".to_owned(), "GET".to_owned()),
        ]
    );
}

#[test]
fn caps_diff_content_at_100_files_and_marks_oversized_blobs() {
    let changes: Vec<Value> = (0..101)
        .map(|index| json!({ "item": { "path": format!("/file-{index}") }, "changeType": "edit" }))
        .collect();
    let big = "a".repeat(500_001);
    let http = FakeHttp::new(move |request: &HttpRequest| {
        let value = match endpoint_of(&request.url).as_str() {
            "connectionData" => fixture()["connection"].clone(),
            "42" => fixture()["pulls"]["value"][0].clone(),
            "iterations" => fixture()["iterations"].clone(),
            "changes" => {
                if query_param(&request.url, "$skip").as_deref() == Some("0") {
                    json!({ "changeEntries": changes[..100], "nextSkip": 100 })
                } else {
                    json!({ "changeEntries": changes[100..] })
                }
            }
            "items" => {
                if query_param(&request.url, "path").as_deref() == Some("/file-0") {
                    json!({ "content": big.clone() })
                } else {
                    json!({ "content": "a" })
                }
            }
            _ => json!({ "value": [] }),
        };
        json_reply(200, value)
    });
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let detail = azure.get_pull_request(42, true);
    let detail = match detail {
        Ok(detail) => detail,
        Err(error) => panic!("detail failed: {error}"),
    };
    assert_eq!(detail.files.len(), 101);
    let too_large: Vec<String> = detail
        .files
        .iter()
        .filter(|file| file.too_large)
        .map(|file| file.path.clone())
        .collect();
    assert_eq!(too_large, vec!["file-0".to_owned(), "file-100".to_owned()]);
    let items = http
        .requests
        .borrow()
        .iter()
        .filter(|request| endpoint_of(&request.url) == "items")
        .count();
    assert_eq!(items, 200);
}

#[test]
fn uses_project_level_wiql_for_active_work_and_keeps_the_wiql_order() {
    let http = FakeHttp::new(
        |request: &HttpRequest| match endpoint_of(&request.url).as_str() {
            "wiql" => json_reply(200, json!({ "workItems": [{ "id": 21 }, { "id": 19 }] })),
            "workitemsbatch" => json_reply(
                200,
                json!({ "value": [fixture()["item"].clone(), { "id": 21, "fields": fixture()["item"]["fields"].clone() }] }),
            ),
            _ => json_reply(200, json!({ "value": [] })),
        },
    );
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let ids: Vec<u64> = azure
        .my_work_items()
        .unwrap_or_default()
        .iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(ids, vec![21, 19]);
    let first = http.requests.borrow().first().cloned();
    let first = first.unwrap_or_default();
    assert_eq!(path_of(&first.url), "/team/Project%20One/_apis/wit/wiql");
    let query = body_json(&first)["query"].as_str().unwrap_or("").to_owned();
    assert!(query.contains("[System.State] NOT IN ('Closed','Done','Removed')"));
    assert!(query.contains("@CurrentIteration ORDER BY [System.ChangedDate] DESC"));
}

#[test]
fn links_azure_pull_requests_and_board_items_to_each_other() {
    let http = FakeHttp::new(|request: &HttpRequest| {
        let fixture = fixture();
        match endpoint_of(&request.url).as_str() {
            "connectionData" => json_reply(200, fixture["connection"].clone()),
            "pullRequests" => json_reply(200, fixture["pulls"].clone()),
            "workitems" => json_reply(200, json!({ "value": [{ "id": "19", "url": "x" }] })),
            "wiql" => json_reply(200, json!({ "workItems": [{ "id": 19 }] })),
            "workitemsbatch" => {
                let body = body_json(request);
                assert_eq!(body["$expand"], "relations");
                let mut item = fixture["item"].clone();
                item["relations"] = json!([
                    { "rel": "ArtifactLink", "url": "vstfs:///Git/PullRequestId/p1%2Fr1%2F42" },
                    { "rel": "Hyperlink", "url": "https://x" }
                ]);
                json_reply(200, json!({ "value": [item] }))
            }
            _ => json_reply(200, json!({ "value": [] })),
        }
    });
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let prs = azure.list_my_pull_requests().unwrap_or_default();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].id, 42);
    assert_eq!(prs[0].work_items, vec![19]);
    let board = azure
        .board_work_items(BoardScope::Sprint)
        .unwrap_or_default();
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].id, 19);
    assert_eq!(board[0].description, "");
    assert_eq!(board[0].pull_requests, vec![42]);
}

#[test]
fn gives_every_pull_request_the_same_notice_when_linked_work_items_cannot_be_read() {
    let http = FakeHttp::new(
        |request: &HttpRequest| match endpoint_of(&request.url).as_str() {
            "connectionData" => json_reply(200, fixture()["connection"].clone()),
            "pullRequests" => json_reply(200, fixture()["pulls"].clone()),
            "workitems" => HttpReply {
                status: 403,
                body: String::new(),
            },
            _ => empty_list(),
        },
    );
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let prs = azure.list_my_pull_requests().unwrap_or_default();
    assert!(prs[0].work_items.is_empty());
    assert!(prs[0].notices.contains(
        &"Linked work items unavailable. Missing Work Items read permission.".to_owned()
    ));
}

#[test]
fn reports_permission_failures_per_section_and_uses_the_documented_deployment_history_endpoint() {
    let http = FakeHttp::new(
        |request: &HttpRequest| match endpoint_of(&request.url).as_str() {
            "connectionData" => json_reply(200, fixture()["connection"].clone()),
            "42" => json_reply(200, fixture()["pulls"]["value"][0].clone()),
            "App" => json_reply(200, json!({ "id": "repo-guid" })),
            "environments" => json_reply(200, json!({ "value": [{ "id": 12, "name": "Dev" }] })),
            _ => HttpReply {
                status: 403,
                body: String::new(),
            },
        },
    );
    let cli = ScriptedCli::new(|_: &CliCall<'_>| CliReply::default());
    let credentials = AzureCredentials::new();
    let azure = provider(&cli, &http, &credentials, Some("fixture-token"));
    let pr = azure.get_pull_request(42, false);
    let pr = match pr {
        Ok(pr) => pr,
        Err(error) => panic!("detail failed: {error}"),
    };
    assert_eq!(
        pr.pull.notices,
        vec![
            "Builds unavailable. Missing Build read permission.".to_owned(),
            "PR statuses unavailable. Missing Code read permission.".to_owned(),
            "Review threads unavailable. Missing Code read permission.".to_owned(),
        ]
    );
    let denied = azure.deployments();
    assert_eq!(
        denied.err().map(|e| e.state),
        Some(AccountState::MissingPermission)
    );
    let history = http
        .requests
        .borrow()
        .last()
        .map(|request| request.url.clone())
        .unwrap_or_default();
    assert!(history.contains("/_apis/distributedtask/environments/12/environmentdeploymentrecords"));
    assert_eq!(query_param(&history, "api-version").as_deref(), Some("7.1"));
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
fn az_missing_is_reported_as_cli_missing_and_a_failed_token_as_signed_out() {
    let http = FakeHttp::new(|_: &HttpRequest| json_reply(200, json!({})));
    let missing = ScriptedCli::new(|_: &CliCall<'_>| CliReply {
        ok: false,
        missing: true,
        stdout: String::new(),
        message: String::new(),
    });
    let credentials = AzureCredentials::new();
    let status = provider(&missing, &http, &credentials, None).status();
    assert_eq!(status.state, AccountState::CliMissing);
    assert_eq!(status.provider, ProviderKind::Azure);

    let signed_out = ScriptedCli::new(|_: &CliCall<'_>| CliReply {
        ok: false,
        missing: false,
        stdout: String::new(),
        message: "ERROR: Please run az login".into(),
    });
    let credentials = AzureCredentials::new();
    let status = provider(&signed_out, &http, &credentials, None).status();
    assert_eq!(status.state, AccountState::SignedOut);
    assert_eq!(status.command.as_deref(), Some("az login"));
    assert_eq!(status.via, None);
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
