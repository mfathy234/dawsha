use crate::support::{info, temp_dir, FakeClock};
use dawsha_recordings::format::MAX_RECORDING_BYTES;
use dawsha_recordings::{Clock, Recorder, Size};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const WALL: i64 = 1_760_000_000_000;
const SIZE: Size = Size { cols: 80, rows: 24 };

fn setup(name: &str) -> (PathBuf, Arc<FakeClock>, Recorder) {
    let root = temp_dir(name).join("recordings");
    let clock = FakeClock::new(WALL);
    let recorder = Recorder::new(root.clone(), clock.clone() as Arc<dyn Clock>);
    (root, clock, recorder)
}

fn cast_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(days) = fs::read_dir(root) else {
        return found;
    };
    for day in days.flatten() {
        for file in fs::read_dir(day.path()).into_iter().flatten().flatten() {
            if file.path().extension().is_some_and(|e| e == "cast") {
                found.push(file.path());
            }
        }
    }
    found
}

fn lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .expect("cast readable")
        .lines()
        .map(|line| serde_json::from_str(line).expect("json line"))
        .collect()
}

fn events(path: &Path) -> Vec<Value> {
    lines(path).into_iter().skip(1).collect()
}

fn sidecar(cast: &Path) -> Value {
    let text = fs::read_to_string(cast.with_extension("json")).expect("sidecar");
    serde_json::from_str(&text).expect("sidecar json")
}

#[test]
fn start_writes_header_and_sidecar_then_flushed_output_is_timed_from_start() {
    let (root, clock, mut recorder) = setup("start");
    recorder.set_enabled(true);
    let id = recorder
        .start(
            "term-1",
            info("claude"),
            Size {
                cols: 100,
                rows: 30,
            },
        )
        .expect("start")
        .expect("enabled");
    assert!(id.contains("/term-1-"), "{id}");
    clock.advance(1500);
    recorder.output("term-1", b"hello\r\n").expect("output");
    recorder.stop("term-1", Some(0)).expect("stop");

    let [cast] = cast_files(&root).try_into().expect("one recording");
    let all = lines(&cast);
    assert_eq!(all[0]["width"], 100);
    assert_eq!(all[0]["height"], 30);
    assert_eq!(all[0]["title"], "Add retry");
    assert_eq!(all[1], serde_json::json!([1.5, "o", "hello\r\n"]));
    assert_eq!(all[2], serde_json::json!([1.5, "m", "exit"]));

    let meta = sidecar(&cast);
    assert_eq!(meta["terminalId"], "term-1");
    assert_eq!(meta["projectName"], "Billing");
    assert_eq!(meta["agent"], "claude");
    assert_eq!(meta["cols"], 100);
    assert_eq!(meta["exitCode"], 0);
    assert_eq!(meta["endedAt"], WALL + 1500);
    assert!(meta["endReason"].is_null());
}

#[test]
fn utf8_split_between_two_output_calls_is_recorded_intact() {
    let (root, _clock, mut recorder) = setup("utf8");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    let bytes = "مرحبا".as_bytes();
    let (first, second) = bytes.split_at(3);
    recorder.output("t", first).expect("output");
    recorder.output("t", second).expect("output");
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    let text: String = events(&cast)
        .iter()
        .map(|e| e[2].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(text, "مرحبا");
}

#[test]
fn enter_in_an_agent_tab_adds_a_throttled_prompt_marker_and_never_records_typed_text() {
    let (root, clock, mut recorder) = setup("prompt");
    recorder.set_enabled(true);
    recorder
        .start("agent", info("claude"), SIZE)
        .expect("start")
        .expect("id");
    recorder.input("agent", "secret\r").expect("input");
    clock.advance(500);
    recorder.input("agent", "again\r").expect("input");
    clock.advance(600);
    recorder.input("agent", "third\r").expect("input");
    recorder.input("agent", "no enter").expect("input");
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    let evs = events(&cast);
    let markers: Vec<&Value> = evs.iter().filter(|e| e[1] == "m").collect();
    assert_eq!(markers.len(), 2);
    assert!(markers.iter().all(|m| m[2] == "prompt"));
    assert!(!fs::read_to_string(&cast).expect("read").contains("secret"));
}

#[test]
fn a_disabled_recorder_creates_no_files() {
    let (root, _clock, mut recorder) = setup("disabled");
    assert_eq!(
        recorder.start("t", info("claude"), SIZE).expect("start"),
        None
    );
    assert!(cast_files(&root).is_empty());
    assert!(recorder.active_ids().is_empty());
}

#[test]
fn turning_recording_off_mid_session_stops_it_on_the_next_output() {
    let (_root, _clock, mut recorder) = setup("off");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.set_enabled(false);
    recorder.output("t", b"more").expect("output");
    assert!(recorder.active_ids().is_empty());
}

#[test]
fn pause_drops_output_and_prompts_and_writes_markers() {
    let (root, clock, mut recorder) = setup("pause");
    recorder.set_enabled(true);
    recorder
        .start("t", info("claude"), SIZE)
        .expect("start")
        .expect("id");
    assert_eq!(recorder.is_paused("t"), Some(false));
    recorder.output("t", b"before").expect("output");
    clock.advance(100);
    assert_eq!(recorder.set_paused("t", true).expect("pause"), Some(true));
    assert_eq!(recorder.is_paused("t"), Some(true));
    recorder.output("t", b"hidden-secret").expect("output");
    recorder.input("t", "x\r").expect("input");
    clock.advance(100);
    assert_eq!(
        recorder.set_paused("t", false).expect("resume"),
        Some(false)
    );
    recorder.output("t", b"after").expect("output");
    recorder.close_all().expect("close");

    let [cast] = cast_files(&root).try_into().expect("one recording");
    let text = fs::read_to_string(&cast).expect("read");
    assert!(!text.contains("hidden-secret"));
    let pairs: Vec<(String, String)> = events(&cast)
        .iter()
        .map(|e| {
            (
                e[1].as_str().unwrap_or_default().into(),
                e[2].as_str().unwrap_or_default().into(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("o".into(), "before".into()),
            ("m".into(), "paused".into()),
            ("m".into(), "resumed".into()),
            ("o".into(), "after".into()),
        ]
    );
    assert_eq!(recorder.set_paused("unknown", true).expect("pause"), None);
    assert_eq!(recorder.is_paused("unknown"), None);
}

#[test]
fn reaching_the_size_limit_writes_a_marker_ends_the_recording_and_ignores_later_output() {
    let (root, clock, mut recorder) = setup("limit");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.output("t", b"ok").expect("output");
    clock.advance(100);
    let big = vec![b'x'; (MAX_RECORDING_BYTES + 10) as usize];
    recorder.output("t", &big).expect("output");
    clock.advance(100);
    recorder.output("t", b"later").expect("output");
    assert!(recorder.active_ids().is_empty());

    let [cast] = cast_files(&root).try_into().expect("one recording");
    assert!(fs::metadata(&cast).expect("meta").len() < MAX_RECORDING_BYTES);
    assert!(!fs::read_to_string(&cast).expect("read").contains("later"));
    let evs = events(&cast);
    assert_eq!(
        evs.last().map(|e| e[2].clone()),
        Some(Value::from("truncated"))
    );
    let meta = sidecar(&cast);
    assert_eq!(meta["endReason"], "size-limit");
    assert!(!meta["endedAt"].is_null());
}
