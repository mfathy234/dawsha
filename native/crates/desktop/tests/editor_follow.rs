//! The view moves only as far as the caret needs.

use dawsha_desktop::ui::code_editor::follow;

#[test]
fn the_caret_stays_in_view_with_room_around_it() {
    assert_eq!(follow(100.0, 400.0, 200.0, 20.0, 40.0, 1000.0), 100.0);
    assert_eq!(follow(100.0, 400.0, 110.0, 20.0, 40.0, 1000.0), 70.0);
    assert_eq!(follow(100.0, 400.0, 490.0, 20.0, 40.0, 1000.0), 150.0);
    assert_eq!(follow(100.0, 400.0, 0.0, 20.0, 40.0, 1000.0), 0.0);
}
