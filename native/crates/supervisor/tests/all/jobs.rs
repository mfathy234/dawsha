//! When the supervisor dies, Windows ends every program it started (they share a kill-on-close job),
//! so agents never linger without a window that can reach them.
//! On macOS the closing terminal hangs up on them instead. What ignores that is ended with its session, and what left
//! the terminal when the next supervisor starts.
use crate::common::{pump_until, running, spawn, Screens, Supervisor};
use std::time::{Duration, Instant};

#[test]
fn programs_end_when_the_supervisor_is_killed() {
    let marker = format!("dawsha-job-test-{}", std::process::id());
    let mut sup = Supervisor::start();
    let mut client = sup.connect();
    let mut screens = Screens::default();
    if cfg!(windows) {
        let command = format!("Write-Output started; Start-Sleep 120 # {marker}");
        spawn(
            &mut client,
            &["powershell.exe", "-NoProfile", "-Command", &command],
        );
    } else {
        // The inner shell stands for what a program starts itself.
        let command = format!("echo started; sh -c 'sleep 120; : {marker}'; : {marker}");
        spawn(&mut client, &["/bin/sh", "-c", &command]);
    }
    assert!(
        pump_until(&mut client, &mut screens, 30, |s| s
            .1
            .first()
            .is_some_and(|id| s.text(*id).contains("started"))),
        "program started"
    );
    assert!(running(&marker), "program is running under the supervisor");

    sup.child.kill().expect("kill supervisor");
    let _ = sup.child.wait();
    let end = Instant::now() + Duration::from_secs(10);
    while running(&marker) {
        assert!(Instant::now() < end, "program outlived the supervisor");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::common::Client;
    use dawsha_core::message::Message;

    const WAITS: &str = "DAWSHA_TEST_WAITS";

    /// Not a test by itself: the test below starts this program again as the detached one.
    #[test]
    fn waits_when_asked() {
        if std::env::var_os(WAITS).is_some() {
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    /// Opens a session with a program that ignores a hang-up and a detached one, both known by `name`.
    fn open(sup: &Supervisor, name: &str) -> (Client, Screens) {
        let mut client = sup.connect();
        let mut screens = Screens::default();
        let me = std::env::current_exe().expect("this program");
        let command = format!(
            "(trap '' HUP; sh -c 'sleep 60; : {name}-stays') & {WAITS}=1 /usr/bin/perl -MPOSIX -e 'setsid; exec @ARGV' '{}' --exact jobs::mac::waits_when_asked {name}-left & echo started; sleep 60",
            me.display()
        );
        spawn(&mut client, &["/bin/sh", "-c", &command]);
        assert!(pump_until(&mut client, &mut screens, 30, |s| s
            .1
            .first()
            .is_some_and(|id| s.text(*id).contains("started"))));
        (client, screens)
    }

    fn eventually(mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// Whether the detached program runs, and not the shell that names it in its script.
    fn left(name: &str) -> bool {
        running(&format!("waits_when_asked {name}-left\n"))
    }

    #[test]
    fn a_closed_session_and_a_gone_supervisor_leave_nothing_behind() {
        let tag = std::process::id();
        let (one, two) = (format!("one-{tag}"), format!("two-{tag}"));
        let mut sup = Supervisor::start();
        let (mut client, screens) = open(&sup, &one);
        let other = Supervisor::start();
        let (mut other_client, other_screens) = open(&other, &two);
        assert!(eventually(|| left(&one) && left(&two)));

        let session = screens.1[0];
        client
            .writer
            .send(&Message::Kill { session })
            .expect("kill");
        assert!(eventually(|| !running(&format!("{one}-stays"))));
        // As on Windows, a program without the terminal stays as long as the supervisor.
        assert!(left(&one));

        sup.child.kill().expect("kill supervisor");
        let _ = sup.child.wait();
        assert!(left(&one));
        let next = Supervisor::start();
        next.connect();
        assert!(eventually(|| !left(&one)));
        assert!(left(&two) && running(&format!("{two}-stays")));

        // The rest ends what this test still runs. The shell goes with its session: macOS hides the environment of its own
        // programs, so a sweep after a crash does not find it.
        let session = other_screens.1[0];
        let close = Message::Kill { session };
        other_client.writer.send(&close).expect("kill");
        assert!(eventually(|| !running(&format!("{two}-stays"))));
        let mut other = other;
        let _ = other.child.kill();
        let _ = other.child.wait();
        let last = Supervisor::start();
        last.connect();
        assert!(eventually(|| !left(&two)));
    }
}
