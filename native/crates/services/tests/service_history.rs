//! Resource history windows, series keys, averaging and graph maths (serviceHistory.test.ts).

use dawsha_services::service_history::{
    graph_ceiling, line_path, series_stats, spark_points, HistoryRing, Reading, ServiceHistory,
    SERIES_POINTS,
};

fn read(key: &str, memory_mb: f64, cpu: Option<f64>) -> Reading {
    Reading {
        key: key.into(),
        memory_mb,
        cpu,
    }
}

fn keys(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

#[test]
fn ring_keeps_only_the_newest_samples_once_full() {
    let mut ring = HistoryRing::new(3).expect("ring");
    for n in [1, 2, 3, 4, 5] {
        ring.push(n);
    }
    assert_eq!(ring.values(), vec![&3, &4, &5]);
    assert_eq!(ring.len(), 3);
}

#[test]
fn ring_rejects_an_empty_capacity() {
    assert!(HistoryRing::<u8>::new(0).is_err());
}

#[test]
fn records_tracked_series_only_and_forgets_the_ones_that_left() {
    let mut history = ServiceHistory::new();
    history
        .record(
            1000,
            &[
                read("1-a", 100.0, Some(2.0)),
                read("2-a", 50.0, None),
                read("3-a", 9.0, Some(1.0)),
            ],
            &keys(&["1-a", "2-a"]),
        )
        .expect("record");
    history
        .record(3000, &[read("1-a", 110.0, Some(4.0))], &keys(&["1-a"]))
        .expect("record");
    let memory: Vec<f64> = history
        .window("1-a", 60, 3000)
        .iter()
        .map(|s| s.memory_mb)
        .collect();
    assert_eq!(memory, vec![100.0, 110.0]);
    assert!(history.window("2-a", 60, 3000).is_empty());
    assert!(history.window("3-a", 60, 3000).is_empty());
}

#[test]
fn starts_a_fresh_series_when_the_same_pid_restarts_under_a_new_key() {
    let mut history = ServiceHistory::new();
    history
        .record(0, &[read("9-100", 10.0, None)], &keys(&["9-100"]))
        .expect("record");
    history
        .record(2000, &[read("9-200", 20.0, None)], &keys(&["9-200"]))
        .expect("record");
    assert!(history.window("9-100", 60, 2000).is_empty());
    assert_eq!(history.window("9-200", 60, 2000).len(), 1);
}

#[test]
fn windows_by_age() {
    let mut history = ServiceHistory::new();
    let mut t = 0;
    while t <= 100_000 {
        history
            .record(t, &[read("a", t as f64 / 1000.0, None)], &keys(&["a"]))
            .expect("record");
        t += 2000;
    }
    let last = history.window("a", 60, 100_000);
    assert_eq!(last[0].at, 40_000);
    assert_eq!(last.len(), 31);
}

#[test]
fn keeps_150_fine_points_and_150_averaged_ones_never_more() {
    let mut history = ServiceHistory::new();
    for i in 0..1000 {
        history
            .record(i * 2000, &[read("a", 1.0, None)], &keys(&["a"]))
            .expect("record");
    }
    let now = 999 * 2000;
    assert_eq!(history.window("a", 300, now).len(), SERIES_POINTS);
    assert_eq!(history.window("a", 900, now).len(), SERIES_POINTS);
}

#[test]
fn averages_three_samples_into_one_coarse_point() {
    let mut history = ServiceHistory::new();
    history
        .record(0, &[read("a", 10.0, Some(3.0))], &keys(&["a"]))
        .expect("record");
    history
        .record(2000, &[read("a", 20.0, Some(6.0))], &keys(&["a"]))
        .expect("record");
    history
        .record(4000, &[read("a", 30.0, None)], &keys(&["a"]))
        .expect("record");
    let window = history.window("a", 900, 4000);
    assert_eq!(window.len(), 1);
    assert_eq!(window[0].at, 4000);
    assert_eq!(window[0].memory_mb, 20.0);
    assert_eq!(window[0].cpu, Some(4.5));
}

#[test]
fn tracks_at_most_32_series() {
    let names: Vec<String> = (0..40).map(|i| format!("k{i}")).collect();
    let readings: Vec<Reading> = names.iter().map(|k| read(k, 1.0, None)).collect();
    let mut history = ServiceHistory::new();
    history.record(0, &readings, &names).expect("record");
    let with_samples = names
        .iter()
        .filter(|k| !history.window(k, 60, 0).is_empty())
        .count();
    assert_eq!(with_samples, 32);
}

#[test]
fn summarises_a_series() {
    assert!(series_stats(&[]).is_none());
    let stats = series_stats(&[2.0, 8.0, 5.0]).expect("stats");
    assert_eq!((stats.latest, stats.peak, stats.average), (5.0, 8.0, 5.0));
}

#[test]
fn rounds_the_ceiling_above_the_peak() {
    assert_eq!(graph_ceiling(0.0, 10.0), 10.0);
    assert_eq!(graph_ceiling(24.0, 10.0), 30.0);
}

#[test]
fn puts_the_newest_point_on_the_right_edge_and_zero_on_the_floor() {
    let points = spark_points(&[0.0, 10.0], 100.0, 50.0, 10.0, 3);
    assert_eq!(points, vec![(50.0, 50.0), (100.0, 0.0)]);
    assert_eq!(line_path(&points), "M50 50 L100 0");
    assert!(spark_points(&[], 100.0, 50.0, 10.0, 3).is_empty());
}
