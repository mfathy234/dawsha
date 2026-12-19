use dawsha_core::ids::SessionId;
use dawsha_supervisor::session::{Session, SpawnSpec};
use std::time::{Duration, Instant};

fn shell(args: &[&str]) -> SpawnSpec {
    SpawnSpec {
        program: "cmd.exe".into(),
        args: args.iter().map(|a| a.to_string()).collect(),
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
    let mut s = Session::spawn(SessionId(1), &shell(&["/c", "echo hello-native"])).unwrap();
    assert!(wait_for(&mut s, "hello-native"));
    assert_eq!(wait_exit(&mut s), Some(0));
    assert_eq!(s.id(), SessionId(1));
}

#[test]
fn input_reaches_the_process() {
    let mut s = Session::spawn(SessionId(2), &shell(&["/q", "/k"])).unwrap();
    s.write_input(b"echo typed-4242\r\n").unwrap();
    assert!(wait_for(&mut s, "typed-4242"));
    s.write_input(b"exit 3\r\n").unwrap();
    assert_eq!(wait_exit(&mut s), Some(3));
}

#[test]
fn deltas_carry_only_changes_with_increasing_seq() {
    let mut s = Session::spawn(SessionId(3), &shell(&["/q", "/k"])).unwrap();
    s.write_input(b"echo first-line\r\n").unwrap();
    assert!(wait_for(&mut s, "first-line"));
    let d1 = s.take_delta(7).expect("changes since start");
    assert_eq!((d1.session, d1.generation, d1.seq), (SessionId(3), 7, 1));
    assert!(d1.rows.iter().any(|(_, t)| t.contains("first-line")));
    s.write_input(b"echo second-line\r\n").unwrap();
    assert!(wait_for(&mut s, "second-line"));
    let d2 = s.take_delta(7).expect("second change");
    assert_eq!(d2.seq, 2);
    assert!(d2
        .rows
        .iter()
        .all(|(_, t)| !t.contains("first-line") || t.contains("second-line")));
    s.kill();
}

#[test]
fn snapshot_then_deltas_rebuild_the_screen() {
    let mut s = Session::spawn(SessionId(4), &shell(&["/q", "/k"])).unwrap();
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

#[test]
fn resize_changes_the_screen_size() {
    let mut s = Session::spawn(SessionId(5), &shell(&["/q", "/k"])).unwrap();
    s.resize(100, 30).unwrap();
    let snap = s.snapshot(1);
    assert_eq!((snap.cols, snap.rows), (100, 30));
    s.kill();
}

#[test]
fn spawning_a_missing_program_is_an_error() {
    let spec = SpawnSpec {
        program: "definitely-not-a-real-program-xyz.exe".into(),
        args: vec![],
        cwd: None,
        env: vec![],
        cols: 80,
        rows: 24,
    };
    assert!(Session::spawn(SessionId(6), &spec).is_err());
}
