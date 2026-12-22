//! The agent bridge: access is off unless enabled, only live agent panes in a registered repository may list, read or draft, and drafts are checked like any plan.

mod common;

use common::temp_folder;
use dawsha_missions::agent_bridge::{
    BridgeHost, CliRequest, InventoryError, MissionAgentBridge, PaneCredentials, PaneIdentity,
};
use dawsha_missions::inventory::{read_inventory, repo_top, ProjectRef};
use dawsha_missions::limits::DOCUMENT_CHARS;
use dawsha_missions::model::{MissionTask, Plan};
use dawsha_missions::planning::Inventory;
use dawsha_missions::store::MissionStore;
use dawsha_missions::view::MissionView;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

type Hook = Box<dyn Fn(&Host) -> Result<(), InventoryError> + Send>;

struct Host {
    panes: Mutex<HashMap<String, (String, PaneIdentity)>>,
    access: Mutex<bool>,
    projects: Mutex<Vec<ProjectRef>>,
    store: Mutex<MissionStore>,
    hook: Mutex<Option<Hook>>,
}

impl Host {
    fn new(projects: Vec<ProjectRef>) -> Self {
        Host {
            panes: Mutex::new(HashMap::new()),
            access: Mutex::new(true),
            projects: Mutex::new(projects),
            store: Mutex::new(MissionStore::open_in_memory().expect("store")),
            hook: Mutex::new(None),
        }
    }

    fn pane(&self, id: &str, cwd: &Path, agent: &str) -> PaneCredentials {
        let token = format!("token-{id}");
        let identity = PaneIdentity {
            pane_id: id.into(),
            agent: agent.into(),
            cwd: cwd.to_path_buf(),
        };
        self.panes
            .lock()
            .unwrap()
            .insert(id.into(), (token.clone(), identity));
        PaneCredentials {
            id: id.into(),
            token,
        }
    }

    fn release(&self, id: &str) {
        self.panes.lock().unwrap().remove(id);
    }

    fn set_access(&self, on: bool) {
        *self.access.lock().unwrap() = on;
    }

    fn stored(&self) -> Vec<MissionView> {
        self.store
            .lock()
            .unwrap()
            .list(&HashSet::new())
            .expect("list")
    }
}

impl BridgeHost for Host {
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity> {
        let panes = self.panes.lock().unwrap();
        panes
            .get(pane_id)
            .filter(|(t, _)| t == token)
            .map(|(_, identity)| identity.clone())
    }
    fn access_enabled(&self) -> bool {
        *self.access.lock().unwrap()
    }
    fn projects(&self) -> Vec<ProjectRef> {
        self.projects.lock().unwrap().clone()
    }
    fn missions(&self) -> Vec<MissionView> {
        self.stored()
    }
    fn create(&self, plan: Plan) -> Result<String, String> {
        self.store.lock().unwrap().create(plan)
    }
    fn repo_root(&self, folder: &Path) -> Option<PathBuf> {
        repo_top(folder)
    }
    fn inventory(&self, projects: &[ProjectRef], id: &str) -> Result<Inventory, InventoryError> {
        let hook = self.hook.lock().unwrap().take();
        if let Some(run) = hook {
            let outcome = run(self);
            *self.hook.lock().unwrap() = Some(run);
            outcome?;
        }
        read_inventory(projects, id).map_err(|message| InventoryError {
            message,
            system: false,
        })
    }
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.org",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

struct World {
    base: PathBuf,
    repo: PathBuf,
    other: PathBuf,
    sub: PathBuf,
    host: Arc<Host>,
    bridge: MissionAgentBridge<HostRef>,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn world(name: &str) -> World {
    let base = temp_folder(name);
    let base = std::fs::canonicalize(&base)
        .map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\")))
        .unwrap_or(base);
    let repo = base.join("repo");
    let other = base.join("other");
    let sub = repo.join("src");
    for dir in [&repo, &other, &sub] {
        std::fs::create_dir_all(dir).expect("folder");
    }
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(sub.join("a.ts"), "export {}\n").expect("write");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "initial"]);
    git(&other, &["init", "-q", "-b", "main"]);
    let projects = vec![
        ProjectRef {
            id: "p".into(),
            folder: repo.clone(),
        },
        ProjectRef {
            id: "o".into(),
            folder: other.clone(),
        },
    ];
    let host = Arc::new(Host::new(projects));
    let bridge = MissionAgentBridge::new(HostRef(host.clone()));
    World {
        base,
        repo: repo.clone(),
        other,
        sub,
        host,
        bridge,
    }
}

fn call(w: &World, args: &[&str], pane: Option<PaneCredentials>, cwd: &Path) -> (bool, Value) {
    let mut full = vec!["missions".to_string()];
    full.extend(args.iter().map(|s| s.to_string()));
    let reply = w.bridge.handle(&CliRequest {
        args: full,
        cwd: cwd.to_path_buf(),
        pane,
    });
    (
        reply.ok,
        serde_json::from_str(&reply.out).expect("reply is JSON"),
    )
}

/// Lets one bridge borrow the shared host, so a test can keep changing the host between calls.
struct HostRef(Arc<Host>);

impl BridgeHost for HostRef {
    fn authenticate(&self, pane_id: &str, token: &str) -> Option<PaneIdentity> {
        self.0.authenticate(pane_id, token)
    }
    fn access_enabled(&self) -> bool {
        self.0.access_enabled()
    }
    fn projects(&self) -> Vec<ProjectRef> {
        self.0.projects()
    }
    fn missions(&self) -> Vec<MissionView> {
        self.0.missions()
    }
    fn create(&self, plan: Plan) -> Result<String, String> {
        self.0.create(plan)
    }
    fn repo_root(&self, folder: &Path) -> Option<PathBuf> {
        self.0.repo_root(folder)
    }
    fn inventory(&self, projects: &[ProjectRef], id: &str) -> Result<Inventory, InventoryError> {
        self.0.inventory(projects, id)
    }
}

fn error_code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("")
}

const DOCUMENT: &str = "# Greeting\n\n- Change the greeting in `src/a.ts`\n";

fn plan(root: &Path, title: &str) -> Plan {
    let root = root.to_string_lossy().into_owned();
    let task = |id: &str, title: &str, path: &str, needs: Vec<&str>| MissionTask {
        id: id.into(),
        title: title.into(),
        milestone: "One".into(),
        repo: root.clone(),
        paths: vec![path.into()],
        needs: needs.into_iter().map(str::to_string).collect(),
        tests: vec!["ok".into()],
        minutes: 10,
        quota: 5,
        verify_command: None,
    };
    Plan {
        bases: Some([(root.clone(), "a".repeat(40))].into()),
        title: title.into(),
        constraints: "Offline".into(),
        parallel: 1,
        autonomy: dawsha_missions::model::Autonomy::Step,
        reserve: 10,
        retries: 0,
        allow_switch: None,
        workers: vec![
            dawsha_missions::model::Worker {
                id: "claude-implementer".into(),
                provider: "claude".into(),
                model: None,
            },
            dawsha_missions::model::Worker {
                id: "claude-reviewer".into(),
                provider: "claude".into(),
                model: None,
            },
        ],
        tasks: vec![
            task("t1", "First", "src/a.ts", vec![]),
            task("t2", "Second", "src/b.ts", vec!["t1"]),
        ],
    }
}

#[test]
fn is_off_unless_the_setting_is_exactly_true() {
    let w = world("bridge-off");
    let pane = w.host.pane("one", &w.sub, "claude");
    w.host.set_access(false);
    for args in [vec!["list"], vec!["status", "x"], vec!["draft", DOCUMENT]] {
        assert_eq!(
            error_code(&call(&w, &args, Some(pane.clone()), &w.sub).1),
            "missions_access_off"
        );
    }
    assert!(w.host.stored().is_empty());
}

#[test]
fn requires_a_live_agent_pane_secret() {
    let w = world("bridge-auth");
    let pane = w.host.pane("one", &w.sub, "claude");
    let wrong = PaneCredentials {
        id: pane.id.clone(),
        token: "wrong".into(),
    };
    assert_eq!(
        error_code(&call(&w, &["list"], Some(wrong), &w.sub).1),
        "unauthorized"
    );
    let shell = w.host.pane("sh", &w.repo, "shell");
    assert_eq!(
        error_code(&call(&w, &["list"], Some(shell), &w.repo).1),
        "unauthorized"
    );
}

#[test]
fn refuses_panes_outside_a_registered_repository() {
    let w = world("bridge-outside");
    let pane = w.host.pane("out", &w.base, "claude");
    assert_eq!(
        error_code(&call(&w, &["list"], Some(pane), &w.base).1),
        "no_project"
    );
}

#[test]
fn has_no_other_commands_and_takes_no_extra_arguments() {
    let w = world("bridge-args");
    let pane = w.host.pane("one", &w.sub, "claude");
    for args in [
        vec!["approve", "x"],
        vec!["list", "x"],
        vec!["status"],
        vec!["draft"],
        vec!["draft", DOCUMENT, "p"],
        vec![],
    ] {
        assert_eq!(
            error_code(&call(&w, &args, Some(pane.clone()), &w.sub).1),
            "bad_request",
            "{args:?}"
        );
    }
}

#[test]
fn lists_and_reads_only_missions_wholly_in_the_pane_repository() {
    let w = world("bridge-list");
    let pane = w.host.pane("one", &w.sub, "claude");
    let mine = w.host.create(plan(&w.repo, "Mine")).unwrap();
    let theirs = w.host.create(plan(&w.other, "Theirs")).unwrap();
    let mut mixed = plan(&w.repo, "Mixed");
    mixed.tasks[1].repo = w.other.to_string_lossy().into_owned();
    let multi = w.host.create(mixed).unwrap();
    let (ok, list) = call(&w, &["list"], Some(pane.clone()), &w.sub);
    assert!(ok);
    let ids: Vec<&str> = list["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [mine.as_str()]);
    assert!(!list
        .to_string()
        .contains(&w.repo.to_string_lossy().replace('\\', "\\\\")));
    for id in [theirs.as_str(), multi.as_str(), "nope"] {
        assert_eq!(
            error_code(&call(&w, &["status", id], Some(pane.clone()), &w.sub).1),
            "not_found"
        );
    }
    let status = &call(&w, &["status", &mine], Some(pane), &w.sub).1["result"];
    assert_eq!(
        status["tasks"][0]["blocked"],
        "Waiting for approval in Dawsha."
    );
    assert_eq!(status["tasks"][1]["blocked"], "Waiting for t1.");
}

#[test]
fn never_returns_secrets_or_absolute_paths() {
    let w = world("bridge-secret");
    let pane = w.host.pane("one", &w.sub, "claude");
    let id = w
        .host
        .create(plan(
            &w.repo,
            "Use password=hunter22 in C:\\Users\\someone\\x",
        ))
        .unwrap();
    let (ok, body) = call(&w, &["status", &id], Some(pane), &w.sub);
    assert!(ok);
    let text = body.to_string();
    assert!(!text.contains("hunter22") && !text.contains("someone"));
    assert_eq!(body["result"]["title"], "[hidden]");
}

#[test]
fn creates_a_new_unapproved_draft_in_the_pane_repository_only() {
    let w = world("bridge-draft");
    let pane = w.host.pane("one", &w.sub, "claude");
    let (ok, body) = call(&w, &["draft", DOCUMENT], Some(pane), &w.sub);
    assert!(ok, "{body}");
    let stored = w.host.stored();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, body["result"]["id"].as_str().unwrap());
    assert_eq!(stored[0].status, "draft");
    assert_eq!(
        stored[0]
            .plan
            .tasks
            .iter()
            .map(|t| t.repo.clone())
            .collect::<Vec<_>>(),
        [w.repo.to_string_lossy().into_owned()]
    );
    assert_eq!(stored[0].plan.allow_switch, Some(false));
    assert_eq!(
        stored[0]
            .plan
            .workers
            .iter()
            .map(|x| x.id.as_str())
            .collect::<Vec<_>>(),
        ["claude-implementer", "claude-reviewer"]
    );
}

#[test]
fn uses_codex_workers_for_a_codex_pane() {
    let w = world("bridge-codex");
    let pane = w.host.pane("cx", &w.sub, "codex");
    call(&w, &["draft", DOCUMENT], Some(pane), &w.sub);
    assert_eq!(
        w.host.stored()[0]
            .plan
            .workers
            .iter()
            .map(|x| x.id.as_str())
            .collect::<Vec<_>>(),
        ["codex-implementer", "codex-reviewer"]
    );
}

#[test]
fn drafts_the_whole_native_rust_port_plan_and_rejects_a_document_over_the_limit() {
    let w = world("bridge-rust");
    let pane = w.host.pane("one", &w.sub, "claude");
    let plan_text = format!(
        "{}\n## Files\n\n- `src/a.ts`\n",
        include_str!("../../../../tests/fixtures/missions/native-rust-port.md")
    );
    let (ok, body) = call(&w, &["draft", &plan_text], Some(pane.clone()), &w.sub);
    assert!(ok, "{body}");
    let stored = w.host.stored();
    assert_eq!(
        body["result"]["tasks"].as_u64().unwrap() as usize,
        stored[0].plan.tasks.len()
    );
    assert!(stored[0].plan.tasks.len() > 15);
    assert_eq!(stored[0].plan.title, "Dawsha in native Rust");
    assert!(stored[0].plan.constraints.chars().count() > 2000);
    let over = "x".repeat(DOCUMENT_CHARS + 1);
    let (_, rejected) = call(
        &w,
        &["draft", &over],
        Some(w.host.pane("over", &w.repo, "claude")),
        &w.repo,
    );
    assert_eq!(error_code(&rejected), "bad_request");
    assert!(rejected["error"]["message"]
        .as_str()
        .unwrap()
        .contains("64,000 characters"));
    assert_eq!(w.host.stored().len(), 1);
}

#[test]
fn rejects_oversized_malformed_secret_and_incomplete_documents() {
    let w = world("bridge-reject");
    let documents = [
        String::new(),
        "   ".into(),
        "x".repeat(64001),
        "€".repeat(42667),
        "a\0b".into(),
        "a\u{1b}[31m".into(),
        "a\u{202e}b".into(),
        "- set api_key=abcdef123456 in `src/a.ts`".into(),
        "- Do something with no file".into(),
    ];
    for (i, text) in documents.iter().enumerate() {
        let pane = w.host.pane(&format!("p{i}"), &w.repo, "claude");
        let (_, body) = call(&w, &["draft", text], Some(pane), &w.repo);
        assert_eq!(error_code(&body), "bad_request", "document {i}");
    }
    assert!(w.host.stored().is_empty());
}

#[test]
fn stores_nothing_when_access_is_revoked_or_the_pane_closes_while_planning() {
    let w = world("bridge-revoke");
    let pane = w.host.pane("one", &w.sub, "claude");
    *w.host.hook.lock().unwrap() = Some(Box::new(|host: &Host| {
        host.set_access(false);
        Ok(())
    }));
    assert_eq!(
        error_code(&call(&w, &["draft", DOCUMENT], Some(pane.clone()), &w.sub).1),
        "missions_access_off"
    );
    w.host.set_access(true);
    *w.host.hook.lock().unwrap() = Some(Box::new(|host: &Host| {
        host.release("one");
        Ok(())
    }));
    assert_eq!(
        error_code(&call(&w, &["draft", DOCUMENT], Some(pane), &w.sub).1),
        "unauthorized"
    );
    assert!(w.host.stored().is_empty());
}

#[test]
fn does_not_leak_internal_errors() {
    let w = world("bridge-internal");
    let pane = w.host.pane("one", &w.sub, "claude");
    *w.host.hook.lock().unwrap() = Some(Box::new(|_: &Host| {
        Err(InventoryError {
            message: "ENOENT C:\\private".into(),
            system: true,
        })
    }));
    let (ok, body) = call(&w, &["draft", DOCUMENT], Some(pane), &w.sub);
    assert!(!ok);
    assert!(!body.to_string().contains("private"));
}

#[test]
fn rate_limits_drafts_per_pane_and_leaves_reads_alone() {
    let w = world("bridge-rate");
    let pane = w.host.pane("one", &w.sub, "claude");
    for _ in 0..5 {
        assert!(call(&w, &["draft", DOCUMENT], Some(pane.clone()), &w.sub).0);
    }
    assert_eq!(
        error_code(&call(&w, &["draft", DOCUMENT], Some(pane.clone()), &w.sub).1),
        "rate_limited"
    );
    assert!(call(&w, &["list"], Some(pane), &w.sub).0);
}

#[test]
fn debug_text_never_holds_the_pane_secret() {
    let request = CliRequest {
        args: vec!["missions".into(), "list".into()],
        cwd: std::path::PathBuf::from("C:\\x"),
        pane: Some(PaneCredentials {
            id: "7".into(),
            token: "s3cret-value".into(),
        }),
    };
    let printed = format!("{request:?} {request:#?}");
    assert!(!printed.contains("s3cret-value"), "{}", printed.len());
}
