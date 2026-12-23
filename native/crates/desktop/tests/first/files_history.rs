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
