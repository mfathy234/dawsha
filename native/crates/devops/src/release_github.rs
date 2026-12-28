//! The release on GitHub, through the same gh sign-in as every other read: what the Releases tab shows, and the calls a
//! confirmed release makes.

use crate::cli::GhCredential;
use crate::github::GithubProvider;
use crate::provider::encode_component as encode;
use crate::release::{
    check_counts, draft_notes, manifest_version, newest_tag, releases_on_tag, CHECK_PAGES,
    MANIFESTS, TOO_MANY_CHECKS,
};
use crate::release_run::{plain_name, Asset, Published, PullState, ReleaseHost, Workflow};
use crate::tasks::failed_logs;
use crate::watch::{parse_rollup, Bucket, WatchCheck};
use crate::watch_text::FixLog;
use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};
use std::io::Read as _;
use std::path::Path;

const DOWNLOAD_MS: u64 = 600_000;
const EARLIER: usize = 3;
const PULL_FIELDS: &str = "number title headRefName headRefOid baseRefName state isDraft updatedAt isCrossRepository mergeable mergeCommit { oid } latestReviews(first:20) { nodes { state author { login } } } commits(last:1) { nodes { commit { oid statusCheckRollup { contexts(first:100) { pageInfo { hasNextPage endCursor } nodes { __typename ... on CheckRun { name status conclusion detailsUrl } ... on StatusContext { context state targetUrl } } } } } } } }";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Earlier {
    pub version: String,
    pub published_at: String,
}

/// Everything the tab shows about one repository.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub default_branch: String,
    /// Open pull requests into the default branch, the likeliest one to release first.
    pub open: Vec<(u64, String)>,
    pub pull: Option<PullState>,
    pub newest_tag: Option<String>,
    pub earlier: Vec<Earlier>,
    pub drafted: String,
    pub fixes: usize,
    pub manifests: Vec<(String, String)>,
    pub workflow: bool,
    pub expects_checks: bool,
    pub failing: Vec<FixLog>,
    /// The merge ways the repository allows, the usual first.
    pub methods: Vec<String>,
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn path_of(name: &str) -> String {
    name.split('/').map(encode).collect::<Vec<_>>().join("/")
}

/// The checks of the head commit. Checks of another commit, or more than were read, count as still running.
fn checks_of(node: &Value) -> Vec<WatchCheck> {
    let commit = &node["commits"]["nodes"][0]["commit"];
    let contexts = &commit["statusCheckRollup"]["contexts"];
    let other = commit["oid"] != node["headRefOid"];
    let mut checks = if other {
        Vec::new()
    } else {
        parse_rollup(Some(&contexts["nodes"]))
    };
    let more = contexts["pageInfo"]["hasNextPage"] == true;
    if other || more {
        let name = if other {
            "Checks not read yet"
        } else {
            TOO_MANY_CHECKS
        };
        checks.push(WatchCheck {
            name: name.to_owned(),
            workflow: String::new(),
            bucket: Bucket::Pending,
            link: String::new(),
            run_id: String::new(),
        });
    }
    checks
}

fn pull_of(node: &Value) -> PullState {
    PullState {
        number: node["number"].as_u64().unwrap_or(0),
        title: text(&node["title"]),
        head_sha: text(&node["headRefOid"]),
        head: text(&node["headRefName"]),
        base: text(&node["baseRefName"]),
        open: node["state"] == "OPEN",
        draft: node["isDraft"] == true,
        updated_at: text(&node["updatedAt"]),
        conflicts: node["mergeable"] == "CONFLICTING",
        fork: node["isCrossRepository"] == true,
        merge_sha: (node["state"] == "MERGED")
            .then(|| text(&node["mergeCommit"]["oid"]))
            .filter(|sha| !sha.is_empty()),
        approved: list(&node["latestReviews"]["nodes"])
            .iter()
            .filter(|review| review["state"] == "APPROVED")
            .map(|review| text(&review["author"]["login"]))
            .collect(),
        checks: checks_of(node),
    }
}

impl GithubProvider<'_> {
    fn get(&self, path: &str) -> Result<Value, String> {
        self.api(&format!("{}{path}", self.repo()), "GET", None)
            .map_err(|error| error.message)
    }

    fn send(&self, path: &str, method: &str, body: Option<&Value>) -> Result<Value, String> {
        self.api(&format!("{}{path}", self.repo()), method, body)
            .map_err(|error| error.message)
    }

    fn credential(&self) -> Option<GhCredential<'_>> {
        self.token.as_deref().map(|token| GhCredential {
            host: &self.remote.host,
            token,
        })
    }

    /// `host/owner/repo`.
    pub fn repo_name(&self) -> String {
        let remote = &self.remote;
        format!("{}/{}/{}", remote.host, remote.owner, remote.repo)
    }

    /// Reads the tab for one repository; `chosen` is the pull request the person picked.
    pub fn release_page(&self, chosen: Option<u64>) -> Result<Page, String> {
        self.login().map_err(|error| error.message)?;
        let info = self.get("")?;
        let default_branch = text(&info["default_branch"]);
        let methods = [
            ("allow_squash_merge", "squash"),
            ("allow_merge_commit", "merge"),
        ]
        .into_iter()
        .chain([("allow_rebase_merge", "rebase")])
        .filter(|(key, _)| info[*key] != false)
        .map(|(_, method)| method.to_owned())
        .collect();
        let open = self.open_pulls(&default_branch)?;
        let number = chosen
            .filter(|n| open.iter().any(|(open, _)| open == n))
            .or_else(|| open.first().map(|(number, _)| *number));
        let tags: Vec<Value> = self
            .pages(&format!("{}/tags", self.repo()))
            .map_err(|error| error.message)?;
        let newest = newest_tag(tags.iter().filter_map(|tag| tag["name"].as_str()));
        let mut page = Page {
            default_branch,
            open,
            methods,
            newest_tag: newest,
            earlier: self.earlier()?,
            ..Page::default()
        };
        if let Some(number) = number {
            self.read_pull(&mut page, number)?;
        }
        Ok(page)
    }

    fn read_pull(&self, page: &mut Page, number: u64) -> Result<(), String> {
        let pull = self.pull(number)?;
        let messages = self.merged_messages(page.newest_tag.as_deref(), &pull)?;
        let messages = messages.iter().map(String::as_str);
        (page.drafted, page.fixes) = draft_notes(messages, &pull.title);
        page.manifests = self.manifests(&pull.head_sha);
        let workflows = self.workflow_texts(&pull.head_sha)?;
        page.workflow = workflows.iter().any(|w| releases_on_tag(w));
        page.expects_checks = !workflows.is_empty();
        if check_counts(&pull.checks).2 > 0 {
            let failed: Vec<_> = pull
                .checks
                .iter()
                .filter(|check| check.bucket == Bucket::Fail)
                .cloned()
                .collect();
            let repo = self.repo_name();
            page.failing = failed_logs(
                &self.tools,
                &self.cwd,
                &failed,
                Some(&repo),
                self.credential(),
            );
        }
        page.pull = Some(pull);
        Ok(())
    }

    /// Release branches first, then the newest.
    fn open_pulls(&self, base: &str) -> Result<Vec<(u64, String)>, String> {
        let path = format!(
            "/pulls?state=open&sort=updated&direction=desc&per_page=30&base={}",
            encode(base)
        );
        let pulls = self.get(&path)?;
        let mut open: Vec<(bool, u64, String)> = list(&pulls)
            .iter()
            .filter(|pull| pull["draft"] != true)
            .filter_map(|pull| {
                let release = text(&pull["head"]["ref"]).starts_with("release");
                Some((!release, pull["number"].as_u64()?, text(&pull["title"])))
            })
            .collect();
        open.sort_by_key(|(other, ..)| *other);
        Ok(open.into_iter().map(|(_, n, title)| (n, title)).collect())
    }

    fn earlier(&self) -> Result<Vec<Earlier>, String> {
        let releases = self.get("/releases?per_page=10")?;
        Ok(list(&releases)
            .iter()
            .filter(|release| release["draft"] != true)
            .take(EARLIER)
            .map(|release| Earlier {
                version: text(&release["tag_name"])
                    .trim_start_matches('v')
                    .to_owned(),
                published_at: text(&release["published_at"]),
            })
            .collect())
    }

    fn merged_messages(&self, tag: Option<&str>, pull: &PullState) -> Result<Vec<String>, String> {
        let commits = match tag {
            Some(tag) => {
                let range = format!("/compare/{}...{}", encode(tag), encode(&pull.head_sha));
                self.get(&range)?["commits"].take()
            }
            None => self.get(&format!("/pulls/{}/commits?per_page=100", pull.number))?,
        };
        Ok(list(&commits)
            .iter()
            .map(|commit| text(&commit["commit"]["message"]))
            .collect())
    }

    fn file(&self, path: &str, at: &str) -> Option<String> {
        let found = self
            .get(&format!("/contents/{}?ref={}", path_of(path), encode(at)))
            .ok()?;
        let packed: String = text(&found["content"]).split_whitespace().collect();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(packed)
            .ok()?;
        String::from_utf8(bytes).ok()
    }

    fn manifests(&self, at: &str) -> Vec<(String, String)> {
        MANIFESTS
            .iter()
            .filter_map(|name| {
                let version = manifest_version(name, &self.file(name, at)?)?;
                Some(((*name).to_owned(), version))
            })
            .collect()
    }

    /// The project's workflows. No folder means none; a folder that cannot be read is an error.
    fn workflow_texts(&self, at: &str) -> Result<Vec<String>, String> {
        let path = format!(
            "{}/contents/.github/workflows?ref={}",
            self.repo(),
            encode(at)
        );
        let Some(found) = self.api_if_there(&path).map_err(|error| error.message)? else {
            return Ok(Vec::new());
        };
        list(&found)
            .iter()
            .take(20)
            .filter_map(|entry| entry["path"].as_str())
            .map(|path| {
                self.file(path, at)
                    .ok_or_else(|| "Could not read a workflow of this project.".to_owned())
            })
            .collect()
    }

    /// Adds the further pages of checks to `node`, one call each.
    fn more_checks(&self, number: u64, node: &mut Value) -> Result<(), String> {
        let fields = "pullRequest(number:$id) { commits(last:1) { nodes { commit { oid statusCheckRollup { contexts(first:100, after:$cursor) { pageInfo { hasNextPage endCursor } nodes { __typename ... on CheckRun { name status conclusion detailsUrl } ... on StatusContext { context state targetUrl } } } } } } } }";
        for _ in 1..CHECK_PAGES {
            let commit = &node["commits"]["nodes"][0]["commit"];
            let page = &commit["statusCheckRollup"]["contexts"]["pageInfo"];
            if page["hasNextPage"] != true {
                break;
            }
            let oid = commit["oid"].clone();
            let asked = json!({ "id": number, "cursor": page["endCursor"] });
            let mut data: Value = self
                .repo_graph(fields, ",$id:Int!,$cursor:String", asked)
                .map_err(|error| error.message)?;
            let next = &mut data["pullRequest"]["commits"]["nodes"][0]["commit"];
            if next["oid"] != oid {
                return Err("The pull request changed while its checks were read.".into());
            }
            let mut next = next["statusCheckRollup"]["contexts"].take();
            let contexts =
                &mut node["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"];
            if let (Some(all), Some(found)) = (
                contexts["nodes"].as_array_mut(),
                next["nodes"].as_array_mut(),
            ) {
                all.append(found);
            }
            contexts["pageInfo"] = next["pageInfo"].take();
        }
        Ok(())
    }

    /// The object a ref points at, only for the exact name.
    fn ref_sha(&self, kind: &str, name: &str) -> Result<Option<String>, String> {
        let refs = self.get(&format!("/git/matching-refs/{kind}/{}", path_of(name)))?;
        let full = format!("refs/{kind}/{name}");
        Ok(list(&refs)
            .iter()
            .find(|found| found["ref"] == full.as_str())
            .map(|found| text(&found["object"]["sha"])))
    }

    fn download_into(
        &self,
        tag: &str,
        name: &str,
        folder: &Path,
        limit: u64,
    ) -> Result<String, String> {
        let repo = self.repo_name();
        let shown = folder.to_string_lossy().into_owned();
        let args = [
            "release", "download", tag, "-R", &repo, "-p", name, "-D", &shown,
        ];
        let reply = self
            .tools
            .gh_with(&self.cwd, &args, DOWNLOAD_MS, self.credential(), None);
        if !reply.ok {
            return Err("The published file could not be downloaded.".into());
        }
        hash_file(&folder.join(name), limit)
    }
}

fn hash_file(path: &Path, limit: u64) -> Result<String, String> {
    let unread = |_| "The downloaded file could not be read.".to_owned();
    let mut file = std::fs::File::open(path).map_err(unread)?;
    if file.metadata().map_err(unread)?.len() > limit {
        return Err("The downloaded file is larger than it should be.".into());
    }
    let mut hash = Sha256::new();
    let mut chunk = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut chunk).map_err(unread)?;
        if read == 0 {
            break;
        }
        hash.update(&chunk[..read]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl ReleaseHost for GithubProvider<'_> {
    fn pull(&self, number: u64) -> Result<PullState, String> {
        let fields = format!("pullRequest(number:$id) {{ {PULL_FIELDS} }}");
        let mut data: Value = self
            .repo_graph(&fields, ",$id:Int!", json!({ "id": number }))
            .map_err(|error| error.message)?;
        let node = &mut data["pullRequest"];
        if node["number"].as_u64() != Some(number) {
            return Err("Could not read the pull request.".into());
        }
        self.more_checks(number, node)?;
        Ok(pull_of(node))
    }

    fn tag_commit(&self, tag: &str) -> Result<Option<String>, String> {
        self.ref_sha("tags", tag)
    }

    fn merge(&self, number: u64, head_sha: &str, method: &str) -> Result<String, String> {
        let body = json!({ "sha": head_sha, "merge_method": method });
        let merged = self.send(&format!("/pulls/{number}/merge"), "PUT", Some(&body))?;
        let sha = text(&merged["sha"]);
        if merged["merged"] != true || sha.is_empty() {
            return Err("GitHub did not merge it.".into());
        }
        Ok(sha)
    }

    fn create_tag(&self, tag: &str, commit: &str) -> Result<(), String> {
        let body = json!({ "ref": format!("refs/tags/{tag}"), "sha": commit });
        self.send("/git/refs", "POST", Some(&body)).map(|_| ())
    }

    fn published(&self, tag: &str) -> Result<Option<Published>, String> {
        let releases = self.get("/releases?per_page=30")?;
        Ok(list(&releases)
            .iter()
            .find(|release| release["tag_name"] == tag && release["draft"] != true)
            .map(|release| Published {
                id: release["id"].as_u64().unwrap_or(0),
                url: text(&release["html_url"]),
                notes: text(&release["body"]),
                assets: list(&release["assets"])
                    .iter()
                    .map(|asset| Asset {
                        name: text(&asset["name"]),
                        size: asset["size"].as_u64().unwrap_or(u64::MAX),
                        digest: asset["digest"].as_str().map(str::to_owned),
                    })
                    .collect(),
            }))
    }

    fn publish(&self, tag: &str, name: &str, notes: &str) -> Result<(), String> {
        let body = json!({ "tag_name": tag, "name": name, "body": notes });
        self.send("/releases", "POST", Some(&body)).map(|_| ())
    }

    fn set_notes(&self, id: u64, notes: &str) -> Result<(), String> {
        let body = json!({ "body": notes });
        self.send(&format!("/releases/{id}"), "PATCH", Some(&body))
            .map(|_| ())
    }

    fn workflow(&self, commit: &str, tag: &str) -> Result<Workflow, String> {
        let path = format!(
            "/actions/runs?head_sha={}&event=push&per_page=30",
            encode(commit)
        );
        let found = self.get(&path)?;
        let runs: Vec<&Value> = list(&found["workflow_runs"])
            .iter()
            .filter(|run| run["head_branch"] == tag)
            .collect();
        let ok = |run: &&Value| run["conclusion"] == "success" || run["conclusion"] == "skipped";
        Ok(if runs.is_empty() {
            Workflow::Unseen
        } else if runs.iter().any(|run| run["status"] != "completed") {
            Workflow::Running
        } else if runs.iter().all(ok) {
            Workflow::Done
        } else {
            Workflow::Failed
        })
    }

    fn branch_head(&self, branch: &str) -> Result<Option<String>, String> {
        self.ref_sha("heads", branch)
    }

    fn delete_branch(&self, branch: &str) -> Result<(), String> {
        let path = format!("/git/refs/heads/{}", path_of(branch));
        self.send(&path, "DELETE", None).map(|_| ())
    }

    fn download_sha256(&self, tag: &str, name: &str, limit: u64) -> Result<String, String> {
        if !plain_name(name) || tag.starts_with('-') {
            return Err("That file name cannot be downloaded safely.".into());
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let folder = std::env::temp_dir().join(format!(
            "dawsha-release-check-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir(&folder).map_err(|_| "No temporary folder for the download.")?;
        let hash = self.download_into(tag, name, &folder, limit);
        let _ = std::fs::remove_dir_all(&folder);
        hash
    }
}

#[cfg(test)]
#[path = "release_github_tests.rs"]
mod tests;
