//! The clean-up deletes: it must touch nothing but the recordings the chosen limits no longer keep.

#[allow(dead_code)]
mod support;

use dawsha_recordings::format::{recording_id, RecordingMeta};
use dawsha_recordings::limits::{clean, plan, Limits};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: i64 = 86_400_000;

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap() + DAY
}

fn record(root: &Path, terminal: &str, started: i64, ended: bool) -> (String, PathBuf) {
    let id = recording_id(terminal, started);
    let meta = RecordingMeta {
        id: id.clone(),
        terminal_id: terminal.into(),
        project_id: None,
        project_name: String::new(),
        agent: "shell".into(),
        title: String::new(),
        cwd: String::new(),
        started_at: started,
        ended_at: ended.then_some(started + 1000),
        exit_code: None,
        end_reason: None,
        cols: 80,
        rows: 24,
    };
    let cast = root.join(format!("{id}.cast"));
    std::fs::create_dir_all(cast.parent().unwrap()).unwrap();
    std::fs::write(&cast, "{\"version\":2,\"width\":80,\"height\":24}\n").unwrap();
    let sidecar = root.join(format!("{id}.json"));
    std::fs::write(&sidecar, meta.to_json()).unwrap();
    // The age of a recording is when its files were last written.
    let written = UNIX_EPOCH + Duration::from_millis(u64::try_from(started).unwrap());
    for file in [&cast, &sidecar] {
        let open = std::fs::File::options().write(true).open(file).unwrap();
        open.set_modified(written).unwrap();
    }
    (id, cast)
}

fn days(keep: u32) -> Limits {
    Limits {
        keep_days: Some(keep),
        max_megabytes: None,
    }
}

#[test]
fn only_old_finished_recordings_of_its_own_are_deleted() {
    let root = support::temp_dir("limits");
    let old = now() - 40 * DAY;
    let (gone, gone_cast) = record(&root, "term-old", old, true);
    let (_, open_cast) = record(&root, "term-open", old + 1, false);
    let (live, live_cast) = record(&root, "term-live", old + 2, true);
    let (_, fresh_cast) = record(&root, "term-new", now() - DAY, true);
    let stranger = gone_cast.with_file_name("notes.cast");
    std::fs::write(&stranger, "mine").unwrap();
    std::fs::write(stranger.with_extension("json"), "{}").unwrap();
    let live = HashSet::from([live]);

    let none = Limits::default();
    assert!(plan(&root, now(), none, &live).ids.is_empty());
    assert!(clean(&root, now(), none, &live).is_empty());

    assert_eq!(plan(&root, now(), days(14), &live).ids, vec![gone.clone()]);
    assert_eq!(clean(&root, now(), days(14), &live), vec![gone]);
    assert!(!gone_cast.exists());
    for kept in [open_cast, live_cast, fresh_cast, stranger] {
        assert!(kept.exists(), "{}", kept.display());
    }
    let _ = std::fs::remove_dir_all(&root);
}
