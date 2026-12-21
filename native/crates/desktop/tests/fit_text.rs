//! Long titles are cut to fit a row: they end in "…", cut only between characters, and short
//! titles pass through unchanged.
use dawsha_desktop::ui::{fit_text, fit_width, text_width, Role};

#[test]
fn short_text_is_unchanged() {
    assert_eq!(fit_text("build", 10), "build");
    assert_eq!(fit_text("build", 5), "build");
    assert_eq!(fit_text("", 3), "");
}

#[test]
fn long_text_is_cut_and_ends_in_an_ellipsis() {
    assert_eq!(fit_text("refactor the session list", 10), "refactor …");
    assert_eq!(
        fit_text("refactor the session list", 10).chars().count(),
        10
    );
}

#[test]
fn zero_room_leaves_only_the_ellipsis() {
    assert_eq!(fit_text("anything", 0), "…");
    assert_eq!(fit_text("anything", 1), "…");
}

#[test]
fn arabic_text_is_never_split_inside_a_character() {
    let title = "ملف الطلبات الشهرية للعملاء";
    let cut = fit_text(title, 8);
    assert_eq!(cut.chars().count(), 8);
    assert!(cut.ends_with('…'));
    assert!(title.starts_with(cut.trim_end_matches('…')));
}

#[test]
fn multi_byte_text_is_cut_on_character_boundaries() {
    let title = "café-résumé-naïve-日本語タイトル";
    let cut = fit_text(title, 6);
    assert_eq!(cut, "café-…");
}

#[test]
fn a_title_is_cut_to_the_measured_width_of_its_row() {
    for title in [
        "refactor the session list so that it groups by project",
        "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
        "iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii",
        "ملف الطلبات الشهرية للعملاء والموردين في الربع الأخير",
    ] {
        let cut = fit_width(title, 160.0, Role::Label, None);
        assert!(cut.ends_with('…'), "{title} was not cut");
        assert!(text_width(&cut, Role::Label, None) <= 160.0, "{cut}");
        let longer = fit_text(title, cut.chars().count() + 1);
        assert!(
            text_width(&longer, Role::Label, None) > 160.0,
            "{cut} leaves room for another character"
        );
    }
}

#[test]
fn a_title_that_fits_is_unchanged() {
    let title = "build";
    let width = text_width(title, Role::Label, None);
    assert_eq!(fit_width(title, width, Role::Label, None), title);
}
