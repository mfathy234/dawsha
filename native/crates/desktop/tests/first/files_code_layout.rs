//! The caret sits over the text: its place comes from the line alone, so no text moves with it.
use dawsha_desktop::ui::code_layout::{boundaries, column_at_x, selection_runs};
use dawsha_desktop::ui::fonts;

fn load_fonts() {
    let mut system = iced::advanced::graphics::text::font_system()
        .write()
        .expect("font system locks");
    for file in fonts::FILES {
        system.load_font(std::borrow::Cow::Borrowed(file));
    }
}

#[test]
fn caret_places_in_an_arabic_line_follow_the_reading_order() {
    load_fonts();
    let line = "مرحبا";
    let edges = boundaries(line, 13.0);
    assert_eq!(edges.len(), 6);
    assert!(
        edges[0] > edges[5],
        "the line starts at the right: {edges:?}"
    );
    assert!(edges.windows(2).all(|pair| pair[1] < pair[0]), "{edges:?}");
    assert_eq!(column_at_x(line, edges[0], 13.0), 0);
    assert_eq!(column_at_x(line, edges[5], 13.0), 5);
    assert_eq!(selection_runs(line, 0, 5, 13.0).len(), 1);
}
