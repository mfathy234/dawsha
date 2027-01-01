use crate::common::{one_line, parts, OPEN_SHELL};
use dawsha_core::ids::SessionId;
use dawsha_supervisor::session::{Session, SpawnSpec};
use std::time::{Duration, Instant};

fn shell(command: &[&str]) -> SpawnSpec {
    let (program, args) = parts(command);
    SpawnSpec {
        program,
        args,
        cwd: None,
        env: vec![],
        cols: 80,
        rows: 24,
    }
}

fn wait_for(s: &mut Session, text: &str) -> bool {
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end {
        s.pump();
        if s.lines().iter().any(|l| l.contains(text)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    false
}

fn wait_exit(s: &mut Session) -> Option<i32> {
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end {
        s.pump();
        if let Some(code) = s.exit_code() {
            return code;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    panic!("process did not exit")
}

#[test]
fn runs_a_command_and_shows_its_output() {
    let mut s = Session::spawn(SessionId(1), &shell(&one_line("echo hello-native"))).unwrap();
    assert!(wait_for(&mut s, "hello-native"));
    assert_eq!(wait_exit(&mut s), Some(0));
    assert_eq!(s.id(), SessionId(1));
}

#[test]
fn input_reaches_the_process() {
    let mut s = Session::spawn(SessionId(2), &shell(OPEN_SHELL)).unwrap();
    s.write_input(b"echo typed-4242\r\n").unwrap();
    assert!(wait_for(&mut s, "typed-4242"));
    s.write_input(b"exit 3\r\n").unwrap();
    assert_eq!(wait_exit(&mut s), Some(3));
}

#[test]
fn snapshot_then_deltas_rebuild_the_screen() {
    let mut s = Session::spawn(SessionId(4), &shell(OPEN_SHELL)).unwrap();
    s.write_input(b"echo one\r\n").unwrap();
    assert!(wait_for(&mut s, "one"));
    let base = s.snapshot(9);
    s.write_input(b"echo two\r\n").unwrap();
    assert!(wait_for(&mut s, "two"));
    let delta = s.take_delta(9).expect("delta");
    let rebuilt = base.apply(&delta).expect("applies");
    let mut live = s.lines();
    live.resize(rebuilt.lines.len(), String::new());
    assert_eq!(rebuilt.lines, live);
    s.kill();
}
