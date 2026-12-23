use dawsha_desktop::updates::*;

#[test]
fn modes_are_detected_in_order() {
    assert_eq!(
        detect_mode(true, Some("D:\\Apps"), false),
        UpdateMode::Portable
    );
    assert_eq!(detect_mode(true, Some(""), false), UpdateMode::Installed);
    assert_eq!(detect_mode(false, None, false), UpdateMode::Dev);
    assert_eq!(detect_mode(false, None, true), UpdateMode::Installed);
}
