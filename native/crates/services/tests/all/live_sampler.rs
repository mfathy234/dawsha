//! The live sampler with fake readers and a fake clock: sampling cadence, CPU from two readings, the lease, and the watched-set limits (main/processSampler.ts createLiveSampler).

use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use dawsha_services::error::{ServiceError, ServiceResult};
use dawsha_services::live_sampler::LiveSampler;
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
