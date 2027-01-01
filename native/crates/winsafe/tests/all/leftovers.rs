//! Ending trees, sessions and marked programs on a Mac, with real processes that this test starts itself.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use dawsha_winsafe::leftovers::{end_left_over, end_own, end_session, own_mark, MARK};
use dawsha_winsafe::{end_tree, end_tree_of, is_running, process_tree, TreeProcess};

const WAITS: &str = "DAWSHA_TEST_WAITS";

/// Not a test by itself: the other tests start this program again to have one whose environment can be read. macOS
/// hides that of its own programs, such as `sleep`.
#[test]
fn waits_when_asked() {
    if std::env::var_os(WAITS).is_some() {
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// A sweep looks at every process, so only one of these tests runs at a time.
fn alone() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A started program, ended with the test.
struct Started(Child);

impl Started {
    fn new(command: &mut Command) -> Self {
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        Self(child.expect("start a program"))
    }

    fn runs(&mut self) -> bool {
        self.0.try_wait().expect("ask for the exit").is_none()
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn waiting(program: &Path, mark: &str) -> Command {
    let mut command = Command::new(program);
    command
        .args(["--exact", "leftovers::waits_when_asked"])
        .env(WAITS, "1")
        .env(MARK, mark);
    command
}

fn me() -> PathBuf {
    std::env::current_exe().expect("this program")
}

fn itself(pid: u32) -> TreeProcess {
    *process_tree(pid).first().expect("a running process")
}

fn mark_of(pid: u32) -> String {
    format!("{pid}-{}", itself(pid).created)
}

/// The mark of a process that has ended.
fn gone_mark() -> String {
    let short = Started::new(Command::new("/bin/sleep").arg("60"));
    mark_of(short.pid())
}

fn eventually(mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// The pids of the programs whose command line ends in `text`.
fn ending_in(text: &str) -> Vec<u32> {
    let listed = Command::new("/bin/ps")
        .args(["-xww", "-o", "pid=,command="])
        .output()
        .expect("list processes");
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|line| line.ends_with(text))
        .filter_map(|line| line.split_whitespace().next()?.parse().ok())
        .collect()
}

/// A number of seconds that no other test sleeps, to know the sleepers by.
fn seconds(test: u32) -> String {
    format!("6{test}.{}", std::process::id())
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("dawsha-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("make a folder");
        Self(folder)
    }

    /// This program, copied to `path` in the folder.
    fn copy(&self, path: &str) -> PathBuf {
        let to = self.0.join(path);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("make a folder");
        std::fs::copy(me(), &to).expect("copy this program");
        to
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_tree_ends_with_its_detached_children_and_nothing_else() {
    let _alone = alone();
    let mut other = Started::new(Command::new("/bin/sleep").arg("60"));
    let nap = seconds(1);
    let script = format!(
        "sleep {nap} & /usr/bin/perl -MPOSIX -e 'setsid; exec @ARGV' /bin/sleep {nap} & sh -c 'trap \"\" HUP TERM; sleep {nap}; :'; :"
    );
    let mut root = Started::new(Command::new("/bin/sh").args(["-c", &script]));
    assert!(eventually(|| ending_in(&format!("sleep {nap}")).len() == 3));
    end_tree(root.pid()).expect("the tree ends");
    assert!(ending_in(&format!("sleep {nap}")).is_empty());
    assert!(!root.runs());
    assert!(other.runs());
}

#[test]
fn children_started_during_the_kill_end_too() {
    let _alone = alone();
    let nap = seconds(2);
    let script = format!("while :; do /bin/sleep {nap} & /bin/sleep 0.005; done");
    let root = Started::new(Command::new("/bin/sh").args(["-c", &script]));
    let sleepers = || ending_in(&format!("sleep {nap}")).len();
    assert!(eventually(|| sleepers() > 5));
    end_tree(root.pid()).expect("the tree ends");
    assert_eq!(sleepers(), 0);
}

#[test]
fn a_pid_taken_by_another_process_is_not_hit() {
    let _alone = alone();
    let mut now = Started::new(Command::new("/bin/sleep").arg("60"));
    let real = itself(now.pid());
    let before = TreeProcess {
        pid: real.pid,
        created: real.created - 10_000_000,
    };
    assert!(is_running(&real) && !is_running(&before));
    assert!(end_tree_of(&before), "the earlier process is gone");
    assert!(now.runs());
    assert!(end_tree(1).is_err() && end_tree(std::process::id()).is_err());
}

/// Starts a session whose leader runs `script`, as a terminal does.
fn session(script: &str) -> Started {
    let leader = ["-MPOSIX", "-e", "setsid; exec @ARGV", "/bin/sh", "-c"];
    let mut command = Command::new("/usr/bin/perl");
    Started::new(command.args(leader).arg(script).env(WAITS, "1"))
}

#[test]
fn a_session_ends_what_ignores_the_hang_up_but_not_apps_or_what_left_it() {
    let _alone = alone();
    let folder = Folder::new("session");
    let app = folder.copy("Some App.app/Contents/MacOS/Some App");
    let (stays, left) = (seconds(3), seconds(4));
    let script = format!(
        "trap '' HUP; /bin/sleep {stays} & '{}' --exact leftovers::waits_when_asked & /usr/bin/perl -MPOSIX -e 'setsid; exec @ARGV' /bin/sleep {left} & /bin/sleep 0.3",
        app.display()
    );
    let mut leader = session(&script);
    let stays = || ending_in(&format!("sleep {stays}"));
    let left = || ending_in(&format!("sleep {left}"));
    let apps = || {
        ending_in(&format!(
            "{} --exact leftovers::waits_when_asked",
            app.display()
        ))
    };
    leader.0.wait().expect("the leader ends");
    let ended = SystemTime::now();
    assert!(eventually(|| stays().len() == 1
        && left().len() == 1
        && apps().len() == 1));

    assert!(end_session(leader.pid(), ended));
    let after = (stays().len(), left().len(), apps().len());
    for pid in left().into_iter().chain(apps()) {
        let _ = end_tree(pid);
    }
    assert_eq!(after, (0, 1, 1));
}

#[test]
fn a_later_session_with_the_same_number_is_not_hit() {
    let _alone = alone();
    let nap = seconds(5);
    let sleepers = || ending_in(&format!("sleep {nap}"));
    let earlier = SystemTime::now() - Duration::from_secs(5);
    let mut leader = session(&format!(
        "trap '' HUP; /bin/sleep {nap} & read x < /dev/zero"
    ));
    assert!(eventually(|| sleepers().len() == 1));
    // The number belongs to a running program: whoever had it before has nothing left here.
    end_session(leader.pid(), SystemTime::now());
    assert!(leader.runs() && sleepers().len() == 1);

    let _ = leader.0.kill();
    let _ = leader.0.wait();
    let ended = SystemTime::now();
    // A session that ended five seconds ago had the number: everyone in this one was born after that.
    end_session(leader.pid(), earlier);
    assert_eq!(sleepers().len(), 1);
    assert!(end_session(leader.pid(), ended));
    assert_eq!(sleepers().len(), 0);
}

#[test]
fn only_programs_with_exactly_this_mark_end() {
    let _alone = alone();
    let folder = Folder::new("marks");
    let own = own_mark().expect("a mark");
    let mut supervisor = Started::new(Command::new("/bin/sleep").arg("60"));
    let mut marked = Started::new(&mut waiting(&me(), &own));
    let mut spared = [
        ("a longer mark", waiting(&me(), &format!("{own}1"))),
        (
            "another supervisor's",
            waiting(&me(), &mark_of(supervisor.pid())),
        ),
        ("the mark as an argument", {
            let mut command = waiting(&me(), "none");
            command.env_remove(MARK).arg(format!("{MARK}={own}"));
            command
        }),
        ("another variable", {
            let mut command = waiting(&me(), "none");
            command.env_remove(MARK).env(format!("OLD_{MARK}"), &own);
            command
        }),
        (
            "an app",
            waiting(&folder.copy("A.app/Contents/MacOS/A"), &own),
        ),
        ("Dawsha", waiting(&folder.copy("dawsha"), &own)),
    ]
    .map(|(name, mut command)| (name, Started::new(&mut command)));
    std::thread::sleep(Duration::from_millis(300));

    assert!(end_own());
    assert!(!marked.runs());
    for (name, program) in &mut spared {
        assert!(program.runs(), "{name}");
    }
    assert!(supervisor.runs());
}

#[test]
fn only_what_a_gone_supervisor_left_is_left_over() {
    let _alone = alone();
    let own = own_mark().expect("a mark");
    let (pid, created) = own.split_once('-').expect("a pid and a time");
    let created: u64 = created.parse().expect("a time");
    let mut supervisor = Started::new(Command::new("/bin/sleep").arg("60"));
    let mut left = Started::new(&mut waiting(&me(), &gone_mark()));
    // This process has the pid of a supervisor that ended before it began.
    let mut reused = Started::new(&mut waiting(&me(), &format!("{pid}-{}", created - 1)));
    let mut spared = [
        own.as_str(),
        &mark_of(supervisor.pid()),
        "",
        "1",
        "x-1",
        "1-x",
    ]
    .map(|mark| (mark.to_string(), Started::new(&mut waiting(&me(), mark))));
    std::thread::sleep(Duration::from_millis(300));

    assert!(end_left_over());
    assert!(!left.runs() && !reused.runs());
    for (mark, program) in &mut spared {
        assert!(program.runs(), "{mark}");
    }
    assert!(supervisor.runs());
}
