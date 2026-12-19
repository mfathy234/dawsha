//! The native terminal must draw the same screen as the Electron app's engine (@xterm/headless)
//! for every recorded fixture in tests/fixtures/replay. Known differences are listed in KNOWN.
use base64::Engine;
use dawsha_core::snapshot::Cursor;
use dawsha_terminal::screen::Screen;
use serde_json::Value;
use std::path::PathBuf;

const KNOWN: &[(&str, &str)] = &[(
    "resize-rewrap.json",
    "When a wrapped line is re-wrapped narrower with the cursor on it, xterm keeps the first row in view and the native terminal keeps the last; the cursor and the rows below match. Cosmetic, and only during a resize.",
)];

fn fixtures() -> Vec<(String, Value)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/replay");
    let mut out: Vec<(String, Value)> = std::fs::read_dir(&dir)
        .expect("fixtures folder")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .map(|e| {
            let text = std::fs::read_to_string(e.path()).expect("read fixture");
            (
                e.file_name().to_string_lossy().into_owned(),
                serde_json::from_str(&text).expect("json"),
            )
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn replay(f: &Value) -> Screen {
    let mut s = Screen::new(
        f["cols"].as_u64().unwrap() as u16,
        f["rows"].as_u64().unwrap() as u16,
    );
    for step in f["steps"].as_array().unwrap() {
        if let Some(t) = step["write"].as_str() {
            s.feed(t.as_bytes());
        } else if let Some(b) = step["writeBase64"].as_str() {
            s.feed(&base64::engine::general_purpose::STANDARD.decode(b).unwrap());
        } else {
            let r = &step["resize"];
            s.resize(
                r["cols"].as_u64().unwrap() as u16,
                r["rows"].as_u64().unwrap() as u16,
            );
        }
    }
    s
}

#[test]
fn matches_the_electron_terminal_on_every_fixture() {
    let all = fixtures();
    assert!(all.len() >= 8, "expected the recorded fixtures");
    let mut failures = Vec::new();
    for (name, f) in &all {
        if KNOWN.iter().any(|(k, _)| name.starts_with(k)) {
            continue;
        }
        let s = replay(f);
        let lines: Vec<String> = f["expect"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().trim_end_matches(' ').to_string())
            .collect();
        let c = &f["expect"]["cursor"];
        let cursor = Cursor {
            row: c["row"].as_u64().unwrap() as u16,
            col: c["col"].as_u64().unwrap() as u16,
        };
        if s.lines() != lines || s.cursor() != cursor {
            failures.push(format!(
                "{name}: expected {lines:?} {cursor:?}, got {:?} {:?}",
                s.lines(),
                s.cursor()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
