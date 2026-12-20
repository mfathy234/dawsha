//! Key-to-echo latency with nine streaming panes, the same scenario as the Electron baseline
//! (tests/perf/baseline.spec.ts, nine-streaming-panes). Needs Node; ignored by default:
//!   cargo test --release -p dawsha-supervisor --test perf -- --ignored --nocapture
mod common;
use common::{pump_until, spawn, Screens, Supervisor};
use dawsha_core::message::Message;
use std::process::Command;
use std::time::Instant;

#[test]
#[ignore = "perf measurement; needs node"]
fn key_to_echo_with_nine_streaming_panes() {
    let agent = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/support/streamAgent.cjs");
    let agent = agent.to_string_lossy().to_string();
    let sup = Supervisor::start();
    let mut client = sup.connect();
    let mut screens = Screens::default();
    for i in 0..9 {
        let name = format!("claude{i}");
        spawn(&mut client, &["node", &agent, &name]);
    }
    assert!(
        pump_until(&mut client, &mut screens, 30, |s| s.1.len() == 9
            && s.1.iter().all(
                |id| s.text(*id).contains("READY") || s.text(*id).contains("Working")
            )),
        "nine panes started"
    );
    // Let the streams settle, as the Electron run waits before measuring.
    pump_until(&mut client, &mut screens, 15, |_| false);
    let target = screens.1[0];
    let last_echo = |s: &Screens| {
        let text = s.text(target);
        text.match_indices("@@KEY")
            .filter_map(|(i, _)| text[i + 5..].split("@@").next()?.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
    };
    let mut times = Vec::new();
    for _ in 0..20 {
        let before = last_echo(&screens);
        let started = Instant::now();
        client
            .writer
            .send(&Message::Input {
                session: target,
                bytes: b"x".to_vec(),
            })
            .expect("send key");
        pump_until(&mut client, &mut screens, 10, |s| last_echo(s) > before);
        times.push(started.elapsed().as_millis() as u64);
        pump_until(&mut client, &mut screens, 1, |_| false);
    }
    times.sort_unstable();
    let pick = |p: f64| {
        times[((p * times.len() as f64).ceil() as usize)
            .saturating_sub(1)
            .min(times.len() - 1)]
    };
    println!(
        "key-to-echo ms over {} keys: min {} p50 {} p95 {} max {}",
        times.len(),
        times[0],
        pick(0.5),
        pick(0.95),
        times[times.len() - 1]
    );
    let pid = sup.child.id();
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {pid}).PrivateMemorySize64 / 1MB"),
        ])
        .output()
        .expect("ps");
    println!(
        "supervisor private memory MiB: {}",
        String::from_utf8_lossy(&out.stdout).trim()
    );
    assert!(pick(0.95) < 10_000, "echo arrived");
}
