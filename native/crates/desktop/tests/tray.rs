use dawsha_desktop::tray::{action_for, icon_pixels, tooltip, TrayAction, ICON_SIZE};

#[test]
fn tooltip_counts_waiting_sessions() {
    assert_eq!(tooltip(0), "Dawsha");
    assert_eq!(tooltip(3), "Dawsha, 3 waiting for you");
}

#[test]
fn menu_ids_map_to_actions() {
    assert_eq!(action_for("show"), Some(TrayAction::Show));
    assert_eq!(action_for("mini"), Some(TrayAction::ToggleMini));
    assert_eq!(action_for("quit"), Some(TrayAction::Quit));
    assert_eq!(action_for("other"), None);
}

#[test]
fn icon_is_a_rounded_square() {
    let px = icon_pixels(ICON_SIZE);
    assert_eq!(px.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    let alpha = |x: u32, y: u32| px[((y * ICON_SIZE + x) * 4 + 3) as usize];
    assert_eq!(alpha(0, 0), 0, "corners are transparent");
    assert_eq!(alpha(ICON_SIZE / 2, ICON_SIZE / 2), 255);
}
