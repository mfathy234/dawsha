//! The query editor's colouring, line by line.

use dawsha_desktop::ui::sql_highlight::{palette, Settings, SqlHighlighter};
use iced::advanced::text::highlighter::Highlighter;
use iced::Color;

fn coloured(highlighter: &mut SqlHighlighter, line: &str) -> Vec<(String, Color)> {
    highlighter
        .highlight_line(line)
        .map(|(range, colour)| (line[range].to_owned(), colour))
        .collect()
}

#[test]
fn words_strings_numbers_and_comments_take_the_released_colours() {
    for light in [false, true] {
        let colours = palette(light);
        let mut highlighter = SqlHighlighter::new(&Settings {
            first: 0,
            end: 10,
            light,
        });
        let spans = coloured(&mut highlighter, "select name, 12.5 from t -- 'x'");
        assert!(spans.contains(&("select".into(), colours.keyword)));
        assert!(spans.contains(&("12.5".into(), colours.number)));
        assert!(spans.contains(&("-- 'x'".into(), colours.comment)));
        assert!(!spans.iter().any(|(text, _)| text == "name"));
        let spans = coloured(&mut highlighter, "where x = 'ليلى /* no' and y::varchar");
        assert!(spans.contains(&("'ليلى /* no'".into(), colours.string)));
        assert!(spans.contains(&("varchar".into(), colours.kind)));
    }
}

#[test]
fn only_visible_lines_are_coloured_and_an_open_comment_carries_over() {
    let settings = Settings {
        first: 1,
        end: 2,
        light: false,
    };
    let mut highlighter = SqlHighlighter::new(&settings);
    assert!(coloured(&mut highlighter, "select /* a").is_empty());
    let spans = coloured(&mut highlighter, "b */ select");
    assert_eq!(spans[0], ("b */".into(), palette(false).comment));
    assert_eq!(spans[1], ("select".into(), palette(false).keyword));
    assert!(coloured(&mut highlighter, "select").is_empty());

    highlighter.change_line(1);
    assert_eq!(highlighter.current_line(), 1);
    assert_eq!(coloured(&mut highlighter, "c */")[0].0, "c */");
    highlighter.update(&Settings {
        first: 0,
        ..settings
    });
    assert_eq!(highlighter.current_line(), 0);
}
