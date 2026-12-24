//! Shared helpers for the recording tests: a clock the test moves by hand and throwaway folders.

use dawsha_recordings::{Clock, RecordingStart};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

pub struct FakeClock {
    mono: AtomicI64,
    wall: AtomicI64,
}

impl FakeClock {
    pub fn new(wall: i64) -> Arc<Self> {
        Arc::new(Self {
            mono: AtomicI64::new(5_000),
            wall: AtomicI64::new(wall),
        })
    }

    pub fn advance(&self, ms: i64) {
        self.mono.fetch_add(ms, Ordering::SeqCst);
        self.wall.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn monotonic_ms(&self) -> i64 {
        self.mono.load(Ordering::SeqCst)
    }

    fn wall_ms(&self) -> i64 {
        self.wall.load(Ordering::SeqCst)
    }
}

pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-recordings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

pub fn info(agent: &str) -> RecordingStart {
    RecordingStart {
        project_id: Some("p1".into()),
        project_name: "Billing".into(),
        agent: agent.into(),
        title: "Add retry".into(),
        cwd: "C:\\work\\billing".into(),
    }
}
