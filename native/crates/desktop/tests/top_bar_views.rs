//! The top bar folds the views that do not fit into More, in order, and keeps the selected view.
use dawsha_desktop::ui::inline_views;

const WIDTHS: [f32; 6] = [100.0, 100.0, 100.0, 100.0, 100.0, 100.0];

#[test]
fn every_view_stays_when_they_all_fit() {
    assert_eq!(
        inline_views(&WIDTHS, None, 600.0, 60.0),
        vec![0, 1, 2, 3, 4, 5]
    );
}

#[test]
fn leading_views_stay_and_the_rest_fold_beside_more() {
    assert_eq!(inline_views(&WIDTHS, None, 459.0, 60.0), vec![0, 1, 2]);
    assert_eq!(inline_views(&WIDTHS, None, 260.0, 60.0), vec![0, 1]);
}

#[test]
fn the_selected_view_stays_visible_in_place_of_the_last_one() {
    assert_eq!(inline_views(&WIDTHS, Some(5), 459.0, 60.0), vec![0, 1, 5]);
    assert_eq!(inline_views(&WIDTHS, Some(1), 459.0, 60.0), vec![0, 1, 2]);
}

#[test]
fn nothing_fits_but_the_selected_view_still_shows() {
    assert_eq!(inline_views(&WIDTHS, Some(4), 10.0, 60.0), vec![4]);
    assert!(inline_views(&WIDTHS, None, 10.0, 60.0).is_empty());
}
