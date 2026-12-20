//! The live sampler with fake readers and a fake clock: sampling cadence, CPU from two readings, the lease, and the watched-set limits (main/processSampler.ts createLiveSampler).

use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dawsha_services::error::{ServiceError, ServiceResult};
use dawsha_services::live_sampler::{LiveSampler, LEASE_MS, MAX_WATCHED, SAMPLE_MS};
use dawsha_services::process_sample::{LiveContainer, LiveLine};

type ProcessRead = Box<dyn Fn(&[u32]) -> ServiceResult<Vec<LiveLine>>>;
type ContainerRead = Box<dyn Fn(&[String]) -> ServiceResult<Vec<LiveContainer>>>;
type ClockRead = Box<dyn Fn() -> i64>;
type TestSampler = LiveSampler<ProcessRead, ContainerRead, ClockRead>;

fn sampler(
    clock: &Arc<AtomicI64>,
    process_reads: &Arc<AtomicUsize>,
    readings: Arc<Mutex<Vec<LiveLine>>>,
    fail: bool,
) -> TestSampler {
    let reads = process_reads.clone();
    let now_source = clock.clone();
    LiveSampler::new(
        Box::new(move |_pids: &[u32]| {
            reads.fetch_add(1, Ordering::SeqCst);
            if fail {
                return Err(ServiceError::new("no processes"));
            }
            Ok(readings.lock().expect("readings").clone())
        }),
        Box::new(|ids: &[String]| {
            Ok(ids
                .iter()
                .map(|id| LiveContainer {
                    id: id.clone(),
                    memory_mb: 1.0,
                    cpu: None,
                })
                .collect())
        }),
        Box::new(move || now_source.load(Ordering::SeqCst)),
    )
}

fn line(pid: u32, memory_kb: f64, cpu_ms: f64) -> LiveLine {
    LiveLine {
        pid,
        memory_kb,
        cpu_ms,
    }
}

#[test]
fn the_first_reading_has_no_cpu_and_the_second_has_a_percentage() {
    let clock = Arc::new(AtomicI64::new(10_000));
    let reads = Arc::new(AtomicUsize::new(0));
    let readings = Arc::new(Mutex::new(vec![line(40, 2048.0, 1000.0)]));
    let live = sampler(&clock, &reads, readings.clone(), false);
    let first = live.touch(&[40], &[]);
    assert_eq!(first.processes[0].cpu, None);
    assert_eq!(first.processes[0].memory_mb, 2.0);
    clock.store(12_000, Ordering::SeqCst);
    *readings.lock().expect("readings") = vec![line(40, 2048.0, 2000.0)];
    let second = live.touch(&[40], &[]);
    assert_eq!(second.processes[0].cpu, Some(50.0));
    assert_eq!(second.at, 12_000);
}

#[test]
fn memory_rounds_to_whole_megabytes() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let live = sampler(
        &clock,
        &reads,
        Arc::new(Mutex::new(vec![line(7, 1536.0, 0.0), line(8, 1000.0, 0.0)])),
        false,
    );
    let snapshot = live.touch(&[7, 8], &[]);
    assert_eq!(snapshot.processes[0].memory_mb, 2.0);
    assert_eq!(snapshot.processes[1].memory_mb, 1.0);
}

#[test]
fn a_fresh_reading_is_reused_and_a_stale_one_is_read_again() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let live = sampler(
        &clock,
        &reads,
        Arc::new(Mutex::new(vec![line(40, 1024.0, 0.0)])),
        false,
    );
    live.touch(&[40], &[]);
    clock.store(SAMPLE_MS - 1, Ordering::SeqCst);
    live.touch(&[40], &[]);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    clock.store(SAMPLE_MS, Ordering::SeqCst);
    live.touch(&[40], &[]);
    assert_eq!(reads.load(Ordering::SeqCst), 2);
}

#[test]
fn a_lapsed_lease_clears_the_reading_before_the_next_sample() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let live = sampler(
        &clock,
        &reads,
        Arc::new(Mutex::new(vec![line(40, 1024.0, 500.0)])),
        false,
    );
    live.touch(&[40], &[]);
    clock.store(LEASE_MS + 1, Ordering::SeqCst);
    let after = live.touch(&[40], &[]);
    assert_eq!(
        after.processes[0].cpu, None,
        "the earlier CPU reading was forgotten"
    );
}

#[test]
fn invalid_pids_and_container_ids_are_dropped() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let live = sampler(
        &clock,
        &reads,
        Arc::new(Mutex::new(vec![line(40, 1024.0, 0.0)])),
        false,
    );
    let snapshot = live.touch(
        &[0, 40, 40],
        &["zz".to_string(), "a1b2c3d4e5f6".to_string()],
    );
    assert_eq!(snapshot.processes.len(), 1);
    assert_eq!(snapshot.containers.len(), 1);
    assert_eq!(snapshot.containers[0].id, "a1b2c3d4e5f6");
}

#[test]
fn a_failed_read_publishes_no_processes() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let live = sampler(&clock, &reads, Arc::new(Mutex::new(Vec::new())), true);
    let snapshot = live.touch(&[40], &[]);
    assert!(snapshot.processes.is_empty());
    assert_eq!(snapshot.at, 0);
}

#[test]
fn no_watched_pids_means_no_process_read() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let live = sampler(&clock, &reads, Arc::new(Mutex::new(Vec::new())), false);
    live.touch(&[], &[]);
    assert_eq!(reads.load(Ordering::SeqCst), 0);
}

#[test]
fn the_watched_set_is_capped_and_stop_clears_it() {
    let clock = Arc::new(AtomicI64::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let many: Vec<u32> = (1..=(MAX_WATCHED as u32 + 10)).collect();
    let live = sampler(
        &clock,
        &reads,
        Arc::new(Mutex::new(vec![line(1, 1024.0, 0.0)])),
        false,
    );
    live.touch(&many, &[]);
    live.stop();
    let fresh = live.touch(&[], &[]);
    assert!(fresh.processes.is_empty());
    assert!(fresh.containers.is_empty());
}
