use super::*;
use crate::watch::Bucket;
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    pull: RefCell<PullState>,
    tag: RefCell<Option<String>>,
    release: RefCell<Option<Published>>,
    calls: RefCell<Vec<&'static str>>,
}

impl Fake {
    fn said(&self, call: &'static str) {
        self.calls.borrow_mut().push(call);
    }
}

impl ReleaseHost for Fake {
    fn pull(&self, _: u64) -> Result<PullState, String> {
        Ok(self.pull.borrow().clone())
    }
    fn tag_commit(&self, _: &str) -> Result<Option<String>, String> {
        Ok(self.tag.borrow().clone())
    }
    fn merge(&self, _: u64, _: &str, _: &str) -> Result<String, String> {
        self.said("merge");
        self.pull.borrow_mut().merge_sha = Some("merged".into());
        Ok("merged".into())
    }
    fn create_tag(&self, _: &str, commit: &str) -> Result<(), String> {
        self.said("tag");
        self.tag.replace(Some(commit.to_owned()));
        Ok(())
    }
    fn published(&self, _: &str) -> Result<Option<Published>, String> {
        Ok(self.release.borrow().clone())
    }
    fn publish(&self, _: &str, _: &str, _: &str) -> Result<(), String> {
        self.said("publish");
        Err("no network".into())
    }
    fn set_notes(&self, _: u64, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn workflow(&self, _: &str, _: &str) -> Result<Workflow, String> {
        Ok(Workflow::Unseen)
    }
    fn branch_head(&self, _: &str) -> Result<Option<String>, String> {
        Ok(Some("newer".into()))
    }
    fn delete_branch(&self, _: &str) -> Result<(), String> {
        self.said("delete");
        Ok(())
    }
    fn download_sha256(&self, _: &str, _: &str, _: u64) -> Result<String, String> {
        Ok("bad".into())
    }
}

fn pressed() -> (Fake, Run) {
    let check = WatchCheck {
        name: "test".into(),
        workflow: String::new(),
        bucket: Bucket::Pass,
        link: String::new(),
        run_id: String::new(),
    };
    let host = Fake::default();
    host.pull.replace(PullState {
        number: 41,
        head_sha: "seen".into(),
        base: "main".into(),
        open: true,
        checks: vec![check],
        ..PullState::default()
    });
    let run = Run {
        pr: 41,
        tag: "v1.4.0".into(),
        head_sha: "seen".into(),
        base: "main".into(),
        expects_checks: true,
        delete_branch: true,
        ..Run::default()
    };
    (host, run)
}

fn refused(change: impl Fn(&Fake)) {
    let (host, mut run) = pressed();
    change(&host);
    assert_eq!(advance(&host, &mut run, 0), Advance::Failed);
    assert!(host.calls.borrow().is_empty(), "{:?}", run.failed);
    assert_eq!(run.merge_sha, None);
}

#[test]
fn a_change_between_the_press_and_the_merge_stops_it() {
    refused(|host| host.pull.borrow_mut().head_sha = "pushed since".into());
    refused(|host| host.pull.borrow_mut().checks[0].bucket = Bucket::Fail);
    refused(|host| host.pull.borrow_mut().checks[0].bucket = Bucket::Pending);
    refused(|host| host.pull.borrow_mut().checks.clear());
    refused(|host| {
        host.tag.replace(Some("someone else".into()));
    });
}

#[test]
fn checks_started_by_the_merge_do_not_stop_it() {
    let (host, mut run) = pressed();
    assert_eq!(advance(&host, &mut run, 0), Advance::Ran);
    host.pull.borrow_mut().checks[0].bucket = Bucket::Pending;
    assert_eq!(advance(&host, &mut run, 0), Advance::Ran);
    assert!(run.tagged);
    host.pull.borrow_mut().merge_sha = Some("another".into());
    assert_eq!(advance(&host, &mut run, 0), Advance::Failed);
    assert_eq!(*host.calls.borrow(), ["merge", "tag"]);
}

#[test]
fn trying_again_never_repeats_a_finished_step() {
    let (host, mut run) = pressed();
    assert_eq!(advance(&host, &mut run, 0), Advance::Ran);
    assert_eq!(advance(&host, &mut run, 0), Advance::Ran);
    assert_eq!(advance(&host, &mut run, 0), Advance::Failed);
    assert!(run.so_far().contains("not published"));
    host.release.replace(Some(Published::default()));
    run.merge_sha = None;
    run.tagged = false;
    for _ in 0..5 {
        assert_eq!(advance(&host, &mut run, 0), Advance::Ran);
    }
    assert_eq!(*host.calls.borrow(), ["merge", "tag", "publish"]);
    assert_eq!(run.next(), None);
    assert!(run.branch_note.is_some_and(|note| note.starts_with("Kept")));
}

#[test]
fn a_download_is_never_passed_without_a_matching_checksum() {
    let (host, mut run) = pressed();
    run.merge_sha = Some("merged".into());
    run.tagged = true;
    run.shipped = Some(Shipped {
        url: String::new(),
        files: 1,
    });
    let release = |digest: Option<&str>| Published {
        assets: vec![Asset {
            name: "setup.exe".into(),
            size: 10,
            digest: digest.map(str::to_owned),
        }],
        ..Published::default()
    };
    host.release.replace(Some(release(Some("sha256:good"))));
    assert_eq!(advance(&host, &mut run, 0), Advance::Failed);
    assert_eq!(run.verdict, None);
    host.release.replace(Some(release(None)));
    assert_eq!(advance(&host, &mut run, 0), Advance::Ran);
    assert!(matches!(run.verdict, Some(Verdict::Nothing { .. })));
}
