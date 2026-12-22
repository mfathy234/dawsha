//! The caret sits over the text: its place comes from the line alone, so no text moves with it.
use dawsha_desktop::app::files::editor::map_pointer_offset;
use dawsha_desktop::ui::code_layout::{
    boundaries, column_at_x, line_height, selection_runs, PAD_TOP, TEXT_LEFT,
};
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
fn caret_places_run_left_to_right_along_a_latin_line() {
    load_fonts();
    let line = "  return a => b";
    let edges = boundaries(line, 13.0);
    assert_eq!(edges.len(), line.len() + 1);
    assert_eq!(edges[0], 0.0);
    assert!(edges.windows(2).all(|pair| pair[1] > pair[0]));
    for column in [0, line.len() / 2, line.len()] {
        assert_eq!(column_at_x(line, edges[column], 13.0), column);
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

#[test]
fn a_click_lands_on_the_line_and_column_under_it() {
    load_fonts();
    let buffer = dawsha_editor::Buffer::new("first\nsecond line");
    let edges = boundaries("second line", 13.0);
    let point = iced::Point::new(TEXT_LEFT + edges[7], PAD_TOP + line_height(13.0) * 1.5);
    let offset = map_pointer_offset(&buffer, point, 13.0, 0.0);
    let position = buffer.position_of(offset);
    assert_eq!((position.line, position.column), (1, 7));
}
