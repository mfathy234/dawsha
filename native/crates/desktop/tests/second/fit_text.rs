//! Long titles are cut to fit a row: they end in "…", cut only between characters, and short
//! titles pass through unchanged.
use dawsha_desktop::ui::fit_text;

#[test]
fn arabic_text_is_never_split_inside_a_character() {
    let title = "ملف الطلبات الشهرية للعملاء";
    let cut = fit_text(title, 8);
    assert_eq!(cut.chars().count(), 8);
    assert!(cut.ends_with('…'));
    assert!(title.starts_with(cut.trim_end_matches('…')));
}
