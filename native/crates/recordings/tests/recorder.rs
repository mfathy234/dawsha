mod support;

use dawsha_recordings::cast::Marker;
use dawsha_recordings::format::MAX_RECORDING_BYTES;
use dawsha_recordings::{Clock, Recorder, Size};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use support::{info, temp_dir, FakeClock};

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
fn nothing_is_written_until_the_buffer_is_flushed() {
    let (root, clock, mut recorder) = setup("buffer");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.output("t", b"a").expect("output");
    clock.advance(100);
    recorder.output("t", b"b").expect("output");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    assert!(events(&cast).is_empty());
    recorder.flush().expect("flush");
    let data: Vec<String> = events(&cast)
        .iter()
        .map(|e| e[2].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(data, vec!["a", "b"]);
    recorder.close_all().expect("close");
}

#[test]
fn output_arriving_within_20ms_is_coalesced_into_one_event() {
    let (root, clock, mut recorder) = setup("coalesce");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    for i in 0..20 {
        recorder
            .output("t", format!("{i};").as_bytes())
            .expect("output");
        clock.advance(1);
    }
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    let evs = events(&cast);
    assert_eq!(evs.len(), 1);
    assert_eq!(
        evs[0][2],
        "0;1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18;19;"
    );
}

#[test]
fn buffer_writes_early_once_it_passes_64_kilobytes() {
    let (root, _clock, mut recorder) = setup("early");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder
        .output("t", "x".repeat(70_000).as_bytes())
        .expect("output");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    assert_eq!(events(&cast).len(), 1);
    recorder.close_all().expect("close");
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
fn resize_is_recorded_in_order_with_the_output_around_it() {
    let (root, clock, mut recorder) = setup("resize");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.output("t", b"before").expect("output");
    clock.advance(100);
    recorder.resize("t", 120, 40).expect("resize");
    clock.advance(100);
    recorder.output("t", b"after").expect("output");
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    let kinds: Vec<(String, String)> = events(&cast)
        .iter()
        .map(|e| {
            (
                e[1].as_str().unwrap_or_default().into(),
                e[2].as_str().unwrap_or_default().into(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("o".into(), "before".into()),
            ("r".into(), "120x40".into()),
            ("o".into(), "after".into()),
        ]
    );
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
fn plain_shells_get_no_prompt_markers() {
    let (root, _clock, mut recorder) = setup("shellprompt");
    recorder.set_enabled(true);
    recorder
        .start("sh", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.input("sh", "ls\r").expect("input");
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    assert!(events(&cast).is_empty());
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
fn starting_the_same_terminal_again_closes_the_first_recording() {
    let (root, clock, mut recorder) = setup("restart");
    recorder.set_enabled(true);
    let first = recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.output("t", b"one").expect("output");
    clock.advance(10);
    let second = recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    assert_ne!(first, second);
    recorder.close_all().expect("close");
    let files = cast_files(&root);
    assert_eq!(files.len(), 2);
    let closed = files
        .iter()
        .find(|f| {
            f.to_string_lossy()
                .contains(first.split('/').nth(1).unwrap_or_default())
        })
        .expect("first recording");
    assert!(!sidecar(closed)["endedAt"].is_null());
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

#[test]
fn the_size_limit_counts_bytes_not_characters() {
    let (root, _clock, mut recorder) = setup("bytes");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    let text = "€".repeat((MAX_RECORDING_BYTES / 3 + 100) as usize);
    recorder.output("t", text.as_bytes()).expect("output");
    recorder.flush().expect("flush");
    assert!(recorder.active_ids().is_empty());
    assert!(cast_files(&root).len() == 1);
}

#[test]
fn set_title_trims_and_caps_the_title_in_the_sidecar() {
    let (root, _clock, mut recorder) = setup("title");
    recorder.set_enabled(true);
    recorder
        .start("t", info("shell"), SIZE)
        .expect("start")
        .expect("id");
    recorder.set_title("t", "   ").expect("blank ignored");
    recorder
        .set_title("t", &format!("  {}  ", "ع".repeat(250)))
        .expect("title");
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    let title = sidecar(&cast)["title"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert_eq!(title.chars().count(), 200);
    assert!(title.chars().all(|c| c == 'ع'));
}

#[test]
fn a_recording_root_that_cannot_be_created_is_an_error_not_a_panic() {
    let blocker = temp_dir("blocked");
    fs::create_dir_all(blocker.parent().expect("parent")).expect("parent");
    fs::write(&blocker, b"file").expect("blocker file");
    let clock = FakeClock::new(WALL);
    let mut recorder = Recorder::new(blocker.join("nested"), clock as Arc<dyn Clock>);
    recorder.set_enabled(true);
    assert!(recorder.start("t", info("shell"), SIZE).is_err());
    assert!(recorder.active_ids().is_empty());
}

#[test]
fn markers_can_be_added_directly() {
    let (root, _clock, mut recorder) = setup("marker");
    recorder.set_enabled(true);
    recorder
        .start("t", info("codex"), SIZE)
        .expect("start")
        .expect("id");
    recorder.marker("t", Marker::Permission).expect("marker");
    recorder.close_all().expect("close");
    let [cast] = cast_files(&root).try_into().expect("one recording");
    assert_eq!(
        events(&cast),
        vec![serde_json::json!([0, "m", "permission"])]
    );
}
