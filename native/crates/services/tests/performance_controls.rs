use dawsha_services::service_history::{
    HistoryRange, PerformanceControls, Reading, ServiceHistory,
};

fn read(memory_mb: f64) -> Reading {
    Reading {
        key: "service-عربي".to_string(),
        memory_mb,
        cpu: Some(memory_mb / 10.0),
    }
}

#[test]
fn range_windows_trim_history_to_the_electron_choices() {
    let mut history = ServiceHistory::new();
    let tracked = vec!["service-عربي".to_string()];
    for second in 0..=900 {
        history
            .record(second * 1000, &[read(second as f64)], &tracked)
            .expect("record sample");
    }

    let now = 900_000;
    assert_eq!(
        history
            .window_range("service-عربي", HistoryRange::Minute, now)
            .len(),
        61
    );
    assert_eq!(
        history
            .window_range("service-عربي", HistoryRange::FiveMinutes, now)
            .len(),
        150
    );
    assert_eq!(
        history
            .window_range("service-عربي", HistoryRange::FifteenMinutes, now)
            .len(),
        150
    );
    assert!(history
        .window_range("missing", HistoryRange::Minute, now)
        .is_empty());
}

#[test]
fn pausing_sampling_is_sticky_until_resumed() {
    let mut controls = PerformanceControls::default();
    assert!(controls.sampling_enabled());
    controls.pause();
    assert!(controls.is_paused());
    assert!(!controls.sampling_enabled());
    controls.resume();
    assert!(!controls.is_paused());
    assert!(controls.sampling_enabled());
}
