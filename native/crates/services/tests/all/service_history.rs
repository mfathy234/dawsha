//! Resource history windows, series keys, averaging and graph maths (serviceHistory.test.ts).

use dawsha_services::service_history::{Reading, ServiceHistory};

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
