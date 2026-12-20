//! Port of the Electron prWatcher tests, plus the Fix CI and merge tasks, with a fake clock and fake gh.

mod support;

use dawsha_devops::cli::Tools;
use dawsha_devops::tasks::{build_fix_message, merge_watched};
use dawsha_devops::transport::CliReply;
use dawsha_devops::watch::{delivery_state, parse_watched_pr, pipeline_of, DeliveryPr, WatchState};
use dawsha_devops::watch::{Bucket, WatchCheck};
use dawsha_devops::watcher::{PrWatcher, ProviderRead, WatchHost, WatchTarget, WatchUpdate};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use support::{bad, ok, strings, FakeCli, SHA};

type GhReply = Rc<dyn Fn(&[String]) -> CliReply>;
type Provider = Rc<dyn Fn(&WatchTarget) -> Option<ProviderRead>>;

struct World {
    now: Cell<u64>,
    visible: Cell<bool>,
    calls: RefCell<Vec<Vec<String>>>,
    updates: RefCell<Vec<WatchUpdate>>,
    gh: GhReply,
    provider: Provider,
}

struct Host(Rc<World>);

impl WatchHost for Host {
    fn run_gh(&self, _cwd: &str, args: &[String]) -> CliReply {
        self.0.calls.borrow_mut().push(args.to_vec());
        (self.0.gh)(args)
    }
    fn read(&self, target: &WatchTarget) -> Option<ProviderRead> {
        (self.0.provider)(target)
    }
    fn known(&self, folder: &str) -> Option<String> {
        Some(folder.to_owned())
    }
    fn now_ms(&self) -> u64 {
        self.0.now.get()
    }
    fn visible(&self) -> bool {
        self.0.visible.get()
    }
    fn emit(&self, update: WatchUpdate) {
        self.0.updates.borrow_mut().push(update);
    }
}

fn world(gh: impl Fn(&[String]) -> CliReply + 'static) -> Rc<World> {
    Rc::new(World {
        now: Cell::new(1_000_000),
        visible: Cell::new(true),
        calls: RefCell::new(Vec::new()),
        updates: RefCell::new(Vec::new()),
        gh: Rc::new(gh),
        provider: Rc::new(|_| None),
    })
}

fn view(over: &[(&str, Value)]) -> String {
    let mut value = json!({ "number": 34, "title": "T", "url": "https://github.com/o/r/pull/34", "state": "OPEN", "isDraft": false, "mergeStateStatus": "CLEAN", "headRefOid": SHA, "headRefName": "feature/x", "baseRefName": "main", "statusCheckRollup": [] });
    for (key, item) in over {
        value[*key] = item.clone();
    }
    value.to_string()
}

fn target(key: &str, number: Option<u64>, branch: Option<&str>) -> WatchTarget {
    WatchTarget {
        key: key.into(),
        folder: "/r".into(),
        number,
        branch: branch.map(str::to_owned),
    }
}

fn watcher(world: &Rc<World>) -> PrWatcher<Host> {
    PrWatcher::new(Host(Rc::clone(world)))
}

#[test]
fn polls_an_azure_checkout_through_the_provider_and_clears_after_a_branch_change() {
    let world = world(|_| bad("Azure does not use the GitHub CLI"));
    let provider: Provider = Rc::new(|target: &WatchTarget| {
        let state = (target.branch.as_deref() == Some("feature/x")).then(|| {
            delivery_state(&DeliveryPr {
                provider: "azure".into(),
                number: 42,
                title: "Azure PR".into(),
                url: "https://dev.azure.com/team/project/_git/app/pullrequest/42".into(),
                head_sha: SHA.into(),
                branch: "feature/x".into(),
                target: "main".into(),
                pipeline: "failed".into(),
                changes_requested: false,
            })
        });
        Some(ProviderRead::Provider(state.map(Box::new)))
    });
    let mut watcher = PrWatcher::new(ProviderHost {
        inner: Host(Rc::clone(&world)),
        provider,
    });
    watcher.sync(&[target("p1", None, Some("feature/x"))]);
    watcher.tick();
    let first = world.updates.borrow()[0].state.clone().expect("state");
    assert_eq!(
        (first.provider.as_deref(), first.number),
        (Some("azure"), 42)
    );
    assert_eq!(pipeline_of(&first), "failed");
    watcher.sync(&[target("p1", None, Some("future"))]);
    watcher.tick();
    assert_eq!(
        world.updates.borrow().last(),
        Some(&WatchUpdate {
            key: "p1".into(),
            state: None
        })
    );
}

struct ProviderHost {
    inner: Host,
    provider: Provider,
}

impl WatchHost for ProviderHost {
    fn run_gh(&self, cwd: &str, args: &[String]) -> CliReply {
        self.inner.run_gh(cwd, args)
    }
    fn read(&self, target: &WatchTarget) -> Option<ProviderRead> {
        (self.provider)(target)
    }
    fn known(&self, folder: &str) -> Option<String> {
        self.inner.known(folder)
    }
    fn now_ms(&self) -> u64 {
        self.inner.now_ms()
    }
    fn visible(&self) -> bool {
        self.inner.visible()
    }
    fn emit(&self, update: WatchUpdate) {
        self.inner.emit(update)
    }
}

#[test]
fn polls_a_known_pull_request_by_number_every_60_seconds_while_visible() {
    let world = world(|_| ok(&view(&[])));
    let mut watcher = watcher(&world);
    watcher.sync(&[target("p1", Some(34), None)]);
    watcher.tick();
    assert_eq!(
        world.calls.borrow()[0][..3],
        strings(&["pr", "view", "34"])[..]
    );
    assert_eq!(world.updates.borrow().len(), 1);
    world.now.set(world.now.get() + 30_000);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 1);
    world.now.set(world.now.get() + 31_000);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 2);
    assert_eq!(world.updates.borrow().len(), 1);
}

#[test]
fn backs_off_while_the_window_is_hidden() {
    let world = world(|_| ok(&view(&[])));
    let mut watcher = watcher(&world);
    watcher.sync(&[target("p1", Some(34), None)]);
    watcher.tick();
    world.visible.set(false);
    world.now.set(world.now.get() + 120_000);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 1);
    world.now.set(world.now.get() + 200_000);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 2);
}

#[test]
fn never_polls_the_same_pull_request_twice_in_one_tick() {
    let world = world(|_| ok(&view(&[])));
    let mut watcher = watcher(&world);
    watcher.sync(&[target("p1", Some(34), None), target("p2", Some(34), None)]);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 1);
}

#[test]
fn backs_off_after_failures_and_recovers() {
    let fail = Rc::new(Cell::new(true));
    let flag = Rc::clone(&fail);
    let world = world(move |_| {
        if flag.get() {
            bad("network down")
        } else {
            ok(&view(&[]))
        }
    });
    let mut watcher = watcher(&world);
    watcher.sync(&[target("p1", Some(34), None)]);
    watcher.tick();
    world.now.set(world.now.get() + 61_000);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 1);
    world.now.set(world.now.get() + 70_000);
    fail.set(false);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 2);
}

#[test]
fn finds_the_pull_request_of_a_branch_stops_on_merge_and_ignores_default_branches() {
    let state = Rc::new(RefCell::new("OPEN"));
    let flag = Rc::clone(&state);
    let world = world(move |_| ok(&view(&[("state", json!(*flag.borrow()))])));
    let mut watcher = watcher(&world);
    watcher.sync(&[target("p1", None, None)]);
    watcher.tick();
    assert_eq!(world.calls.borrow()[0][..2], strings(&["pr", "view"])[..]);
    assert_eq!(world.calls.borrow()[0][2], "--json");
    *state.borrow_mut() = "MERGED";
    world.now.set(world.now.get() + 61_000);
    watcher.tick();
    assert_eq!(
        world
            .updates
            .borrow()
            .last()
            .and_then(|u| u.state.as_ref())
            .map(|s| s.phase.clone()),
        Some("merged".to_owned())
    );
    world.now.set(world.now.get() + 600_000);
    watcher.tick();
    assert_eq!(world.calls.borrow().len(), 2);

    let main = world_with_head("main");
    let mut other = watcher_for(&main);
    other.sync(&[target("p1", None, None)]);
    other.tick();
    assert!(main.updates.borrow().is_empty());
}

fn world_with_head(head: &str) -> Rc<World> {
    let head = head.to_owned();
    world(move |_| ok(&view(&[("headRefName", json!(head))])))
}

fn watcher_for(world: &Rc<World>) -> PrWatcher<Host> {
    watcher(world)
}

#[test]
fn reports_no_state_for_a_branch_without_a_pull_request_or_a_non_github_remote() {
    let none = world(|_| bad("no pull requests found for branch \"x\""));
    let mut watcher_none = watcher(&none);
    watcher_none.sync(&[target("p1", None, None)]);
    watcher_none.tick();
    assert!(none.updates.borrow().is_empty());

    let other = world(|_| {
        bad("none of the git remotes configured for this repository point to a known GitHub host")
    });
    let mut watcher_other = watcher(&other);
    watcher_other.sync(&[target("p1", None, None)]);
    watcher_other.tick();
    other.now.set(other.now.get() + 120_000);
    watcher_other.tick();
    assert_eq!(other.calls.borrow().len(), 1);
}

#[test]
fn drops_entries_the_renderer_no_longer_lists() {
    let world = world(|_| ok(&view(&[])));
    let mut watcher = watcher(&world);
    watcher.sync(&[target("p1", Some(34), None)]);
    watcher.sync(&[]);
    assert_eq!(watcher.size(), 0);
}

fn failing_check(name: &str, run_id: &str) -> WatchCheck {
    WatchCheck {
        name: name.into(),
        workflow: "CI".into(),
        bucket: Bucket::Fail,
        link: "l".into(),
        run_id: run_id.into(),
    }
}

#[test]
fn fix_ci_fetches_the_failed_log_once_per_run_and_trims_it() {
    let failed = [failing_check("build", "555"), failing_check("lint", "555")];
    let cli = FakeCli::new(|_, _| ok("build\tTest\t2026-01-01T00:00:00Z FAIL a.test.ts\n"));
    let tools = Tools::new(&cli, None);
    let message = build_fix_message(&tools, "/r", 34, &failed).expect("message");
    assert_eq!(cli.calls.borrow().len(), 1);
    assert_eq!(
        cli.args_of(0),
        strings(&["run", "view", "555", "--log-failed"])
    );
    assert!(message.contains("CI failed on PR #34: CI / build, CI / lint: FAIL a.test.ts"));
    assert!(build_fix_message(&tools, "/r", 34, &[]).is_err());
}

fn merge_reply(over: Vec<(&'static str, Value)>) -> impl Fn(&str, &[String]) -> CliReply {
    move |_, args| {
        if args.get(1).map(String::as_str) == Some("view") {
            let fields: Vec<(&str, Value)> = over.iter().map(|(k, v)| (*k, v.clone())).collect();
            ok(&view(&fields))
        } else {
            ok("merged")
        }
    }
}

#[test]
fn merges_with_the_project_command_only_when_open_unchanged_and_ready() {
    let command = "gh pr merge <n> --squash --admin";
    let cli = FakeCli::new(merge_reply(vec![]));
    let tools = Tools::new(&cli, None);
    assert_eq!(
        merge_watched(&tools, "/r", 34, SHA, command),
        Ok("Merged PR #34.".to_owned())
    );
    let head = format!("--match-head-commit={SHA}");
    assert_eq!(
        cli.args_of(cli.calls.borrow().len() - 1),
        strings(&["pr", "merge", "34", "--squash", "--admin", head.as_str()])
    );

    let mismatch = FakeCli::new(merge_reply(vec![("headRefOid", json!("d".repeat(40)))]));
    assert!(merge_watched(&Tools::new(&mismatch, None), "/r", 34, SHA, command).is_err());
    let merged = FakeCli::new(merge_reply(vec![("state", json!("MERGED"))]));
    assert!(merge_watched(&Tools::new(&merged, None), "/r", 34, SHA, command).is_err());
    let blocked = FakeCli::new(merge_reply(vec![("mergeStateStatus", json!("BLOCKED"))]));
    assert!(merge_watched(
        &Tools::new(&blocked, None),
        "/r",
        34,
        SHA,
        "gh pr merge <n> --squash"
    )
    .is_err());
    assert!(blocked
        .calls
        .borrow()
        .iter()
        .all(|(_, args)| args[1] == "view"));
}

#[test]
fn watch_state_from_gh_matches_the_watcher_view() {
    let state: WatchState = parse_watched_pr(&view(&[])).expect("state");
    assert_eq!(state.phase, "ready");
}
