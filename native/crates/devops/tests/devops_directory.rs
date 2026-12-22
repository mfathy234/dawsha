//! The DevOps directory: folder detection, the GitHub default, and per-organization Azure tokens in the encrypted store.

mod support;

use dawsha_accounts::cipher::Cipher;
use dawsha_devops::directory::{DevopsDirectory, ProjectEntry};
use dawsha_devops::model::{AccountState, ProviderKind};
use dawsha_devops::remote::DevopsRemote;
use dawsha_devops::tokens::DevopsTokens;
use dawsha_devops::transport::{CliCall, CliReply, CliRunner, HttpReply, HttpRequest};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use support::{has_arg, json_reply, ok, path_of, FakeHttp, ScriptedCli};

struct Reverse;

impl Cipher for Reverse {
    fn available(&self) -> bool {
        true
    }
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.iter().rev().copied().collect())
    }
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(ciphertext.iter().rev().copied().collect())
    }
}

fn store_folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "dawsha-devops-directory-{}-{name}",
        std::process::id()
    ))
}

fn project(id: &str) -> ProjectEntry {
    ProjectEntry {
        id: id.into(),
        name: id.into(),
        folder: id.into(),
    }
}

fn git_reply(stdout: &str) -> CliReply {
    ok(stdout)
}

fn real_git(folder: &std::path::Path, args: &[&str]) -> CliReply {
    let args: Vec<String> = args.iter().map(|part| (*part).to_string()).collect();
    dawsha_devops::real::RealCli.run(&CliCall {
        cwd: &folder.to_string_lossy(),
        program: "git",
        args: &args,
        env: &[],
        stdin: None,
        timeout_ms: 10_000,
    })
}

#[test]
fn detects_a_real_remote_from_an_isolated_temporary_git_repository() {
    let folder = store_folder("real-git");
    if folder.exists() {
        fs::remove_dir_all(&folder).expect("remove prior temporary repository");
    }
    fs::create_dir_all(&folder).expect("create temporary repository");
    let init = real_git(&folder, &["init", "--quiet"]);
    assert!(init.ok, "git init failed in the temporary repository");
    let remote = real_git(
        &folder,
        &["remote", "add", "origin", "https://github.com/team/app.git"],
    );
    assert!(
        remote.ok,
        "git remote add failed in the temporary repository"
    );

    let http = FakeHttp::new(|_: &HttpRequest| json_reply(200, json!({})));
    let tokens = DevopsTokens::new(folder.join("test-data"), &Reverse);
    let directory = DevopsDirectory::new(
        &dawsha_devops::real::RealCli,
        &http,
        &tokens,
        vec![ProjectEntry {
            id: "repo".into(),
            name: "repo".into(),
            folder: folder.to_string_lossy().into_owned(),
        }],
        &folder.to_string_lossy(),
    );
    let detected = directory.detect_folder(&folder.to_string_lossy());
    assert!(
        detected.is_some(),
        "the real temporary git remote was not detected"
    );
    assert_eq!(detected.map(|item| item.remote_name), Some("origin".into()));
    fs::remove_dir_all(folder).expect("remove temporary repository");
}

#[test]
fn caches_nothing_it_should_not_and_skips_gitlab_and_bitbucket_without_a_github_check() {
    let cli = ScriptedCli::new(|call: &CliCall<'_>| {
        if has_arg(call.args, "remote") {
            git_reply("origin https://gitlab.com/team/app.git (fetch)\nmirror git@bitbucket.org:team/app.git (fetch)")
        } else {
            ok("")
        }
    });
    let http = FakeHttp::new(|_: &HttpRequest| json_reply(200, json!({})));
    let folder = store_folder("unused-a");
    let tokens = DevopsTokens::new(folder, &Reverse);
    let directory = DevopsDirectory::new(&cli, &http, &tokens, vec![], ".");
    assert!(directory.detect_folder("repo").is_none());
    assert!(cli.calls.borrow().iter().all(|call| call.program == "git"));
}

#[test]
fn defers_to_the_github_cli_default_for_multiple_remotes_and_forks() {
    let cli = ScriptedCli::new(|call: &CliCall<'_>| {
        if has_arg(call.args, "remote") {
            if call.cwd == "multi" {
                git_reply("origin git@github.com:sam/app.git (fetch)\nupstream git@github.com:team/app.git (fetch)")
            } else {
                git_reply("origin https://github.com/sam/app.git (fetch)")
            }
        } else {
            ok("{\"isFork\":true}")
        }
    });
    let http = FakeHttp::new(|_: &HttpRequest| json_reply(200, json!({})));
    let tokens = DevopsTokens::new(store_folder("unused-b"), &Reverse);
    let directory = DevopsDirectory::new(&cli, &http, &tokens, vec![], ".");
    let multi = directory.detect_folder("multi");
    let multi = multi.unwrap_or_else(|| panic!("multi remotes not detected"));
    assert!(multi.multiple_github_remotes);
    assert!(directory.uses_github_default("multi", &multi, "github.com/sam/app", None));
    assert!(cli
        .calls
        .borrow()
        .iter()
        .all(|call| !has_arg(&call.args, "repo")));

    let fork = directory.detect_folder("fork");
    let fork = fork.unwrap_or_else(|| panic!("fork remote not detected"));
    assert!(directory.uses_github_default("fork", &fork, "github.com/sam/app", None));
}

#[test]
fn stores_and_retrieves_azure_tokens_per_organization_and_ignores_an_old_host_wide_token() {
    let cli = ScriptedCli::new(|call: &CliCall<'_>| {
        if has_arg(call.args, "remote") {
            git_reply(&format!(
                "origin https://dev.azure.com/{}/_git/app (fetch)",
                call.cwd
            ))
        } else {
            ok("{\"login\":\"sam\"}")
        }
    });
    let http = FakeHttp::new(|request: &HttpRequest| {
        let org = path_of(&request.url)
            .split('/')
            .nth(1)
            .unwrap_or("")
            .to_owned();
        let token = if org == "alpha" {
            "alpha-token"
        } else {
            "beta-token"
        };
        let expected = format!("Basic {}", base64_of(&format!(":{token}")));
        if request.headers.get("Authorization") != Some(&expected) {
            return HttpReply {
                status: 401,
                body: String::new(),
            };
        }
        if path_of(&request.url).ends_with("/connectionData") {
            json_reply(200, json!({ "authenticatedUser": { "id": org } }))
        } else {
            json_reply(200, json!({ "id": "repo" }))
        }
    });
    let folder = store_folder("azure-tokens");
    let _ = fs::remove_dir_all(&folder);
    let tokens = DevopsTokens::new(folder.clone(), &Reverse);
    tokens
        .set("azure", "dev.azure.com", "legacy")
        .unwrap_or_default();
    tokens
        .set("azure", "dev.azure.com/beta", "beta-token")
        .unwrap_or_default();

    let directory = DevopsDirectory::new(
        &cli,
        &http,
        &tokens,
        vec![project("alpha"), project("beta")],
        ".",
    );
    let saved = directory.save_token(
        ProviderKind::Azure,
        "dev.azure.com",
        "alpha-token",
        Some("alpha"),
    );
    let saved = saved.unwrap_or_else(|error| panic!("save failed: {error}"));
    assert_eq!(saved.org.as_deref(), Some("alpha"));
    assert!(saved.has_token);
    assert_eq!(saved.state, AccountState::Connected);
    assert_eq!(
        tokens
            .get("azure", "dev.azure.com/alpha")
            .unwrap_or_default()
            .as_deref(),
        Some("alpha-token")
    );

    let accounts = directory.accounts(false);
    assert!(accounts
        .iter()
        .any(|a| a.org.as_deref() == Some("alpha")
            && a.via == Some(dawsha_devops::model::Via::Token)));
    assert!(accounts.iter().any(
        |a| a.org.as_deref() == Some("beta") && a.via == Some(dawsha_devops::model::Via::Token)
    ));
    assert_eq!(
        tokens
            .get("azure", "dev.azure.com")
            .unwrap_or_default()
            .as_deref(),
        Some("legacy")
    );

    let removed = directory.remove_token(ProviderKind::Azure, "dev.azure.com", Some("alpha"));
    assert!(removed.is_ok());
    assert_eq!(
        tokens
            .get("azure", "dev.azure.com/alpha")
            .unwrap_or_default(),
        None
    );
    assert_eq!(
        tokens
            .get("azure", "dev.azure.com/beta")
            .unwrap_or_default()
            .as_deref(),
        Some("beta-token")
    );
    let _ = fs::remove_dir_all(&folder);
}

#[test]
fn a_remote_with_no_saved_token_is_still_a_valid_remote_for_the_directory() {
    let cli = ScriptedCli::new(|call: &CliCall<'_>| {
        if has_arg(call.args, "remote") {
            git_reply("origin git@github.com:team/app.git (fetch)")
        } else {
            ok("{}")
        }
    });
    let http = FakeHttp::new(|_: &HttpRequest| json_reply(200, json!({})));
    let tokens = DevopsTokens::new(store_folder("unused-d"), &Reverse);
    let directory = DevopsDirectory::new(&cli, &http, &tokens, vec![project("app")], ".");
    let detected = directory.project("app");
    let detected = detected.unwrap_or_else(|| panic!("project not found"));
    let described = directory.describe(&detected);
    assert_eq!(described.provider, Some(ProviderKind::Github));
    assert_eq!(described.host.as_deref(), Some("github.com"));
    assert!(matches!(
        detected.detection.as_ref().map(|d| &d.remote),
        Some(DevopsRemote::Github(_))
    ));
    assert!(directory.project("missing").is_none());
}

fn base64_of(text: &str) -> String {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    STANDARD.encode(text)
}
