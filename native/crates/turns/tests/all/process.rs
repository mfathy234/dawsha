//! Ending a check with everything it started, with real processes.

#![cfg(target_os = "macos")]

use dawsha_turns::process::kill_tree;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};

#[test]
fn a_check_ends_with_what_it_started() {
    let mut check = Command::new("/bin/sh")
        .args(["-c", "sleep 60 & echo started; wait"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("start a check");
    let mut output = BufReader::new(check.stdout.take().expect("its output"));
    let mut line = String::new();
    output.read_line(&mut line).expect("it started");
    let started = std::time::Instant::now();
    kill_tree(check.id()).expect("the check ends");
    // The sleep holds the output open for as long as it runs.
    output.read_to_string(&mut line).expect("the output ends");
    assert!(started.elapsed().as_secs() < 30);
    assert!(!check.wait().expect("it has ended").success());
}
