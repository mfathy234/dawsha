use dawsha_desktop::app::files::nav_history::{History, Point};

#[test]
fn navigation_history_steps_back_then_forward() {
    let mut history = History::default();
    history.record(Point::new("src/one.rs", 4));
    history.record(Point::new("src/two.rs", 9));

    let back = history.back(Point::new("src/three.rs", 2));
    assert_eq!(back, Some(Point::new("src/two.rs", 9)));
    let forward = history.forward(Point::new("src/two.rs", 9));
    assert_eq!(forward, Some(Point::new("src/three.rs", 2)));
}

#[test]
fn a_new_navigation_clears_forward_history_and_duplicate_origins() {
    let mut history = History::default();
    history.record(Point::new("src/one.rs", 4));
    history.back(Point::new("src/two.rs", 9));
    history.record(Point::new("src/one.rs", 4));
    history.record(Point::new("src/branch.rs", 1));

    assert_eq!(history.back_len(), 2);
    assert_eq!(history.forward_len(), 0);
}

#[test]
fn navigation_history_forgets_closed_paths() {
    let mut history = History::default();
    history.record(Point::new("src/one.rs", 4));
    history.record(Point::new("src/two.rs", 9));
    history.back(Point::new("src/three.rs", 2));
    history.forget("src/two.rs");

    assert_eq!(
        history.back(Point::new("src/three.rs", 2)),
        Some(Point::new("src/one.rs", 4))
    );
}
