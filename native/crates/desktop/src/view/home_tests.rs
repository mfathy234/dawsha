//! The board at every width: how many columns it has, and that no card is squeezed.

use super::*;
use crate::settings::Settings;
use crate::theme::palette;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{Pixels, Size};

/// Narrower than this, a card shows two or three words per line.
const NARROWEST_CARD: f32 = 200.0;

fn lay_out(columns: Columns, width: f32) -> Node {
    let app = App::new(None, String::new(), Settings::default());
    let groups = session_groups(&app);
    let look = palette(app.settings.theme, app.settings.accent);
    let mut element: Element<'_, Msg> = board(&app, &groups, columns, look).into();
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("a software renderer");
    let mut tree = Tree::new(&element);
    let limits = Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
    element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits)
}

#[test]
fn the_board_drops_columns_as_it_narrows() {
    assert_eq!(columns_for(1000.0), Columns::Three);
    assert_eq!(columns_for(720.0), Columns::Two);
    assert_eq!(columns_for(512.0), Columns::One);
}

#[test]
fn no_card_is_narrower_than_a_readable_line() {
    let padding = 2.0 * crate::ui::tokens::SP6;
    for page in [
        420.0, 512.0, 607.0, 608.0, 720.0, 927.0, 928.0, 1000.0, 1600.0,
    ] {
        let columns = columns_for(page);
        let width = page - padding;
        let board = lay_out(columns, width);
        for (index, part) in board.children().iter().enumerate() {
            // A part as wide as the board is a row of columns or a card of its own.
            assert!(part.size().width <= width + 0.5, "{page}: part {index}");
            let row = match columns {
                Columns::Three => true,
                Columns::Two => index == 2 || index == 4,
                Columns::One => false,
            };
            if !row {
                continue;
            }
            for cell in part.children() {
                assert!(
                    cell.size().width >= NARROWEST_CARD,
                    "{page}: a card in part {index} is {} wide",
                    cell.size().width
                );
            }
        }
    }
}

/// Every node with its left and right edges on the board.
fn walk(node: &Node, x: f32, seen: &mut impl FnMut(&Node, f32)) {
    let left = x + node.bounds().x;
    seen(node, left);
    for child in node.children() {
        walk(child, left, seen);
    }
}

#[test]
fn welcome_has_room_for_its_last_line_at_every_width() {
    for page in [420.0, 512.0, 720.0, 1000.0, 1600.0] {
        let board = lay_out(columns_for(page), page - 2.0 * crate::ui::tokens::SP6);
        let mut parts = None;
        walk(&board, 0.0, &mut |node, _| {
            // Title, space, today's numbers, space, what to do next.
            if parts.is_none() && node.children().len() == 5 {
                parts = Some(node.children()[4].size().height);
            }
        });
        let height = parts.expect("the Welcome card");
        assert!(height >= 20.0, "{page}: the last line is {height} high");
    }
}

#[test]
fn pip_sits_at_the_end_of_its_card() {
    for page in [512.0, 720.0] {
        let width = page - 2.0 * crate::ui::tokens::SP6;
        let board = lay_out(columns_for(page), width);
        let mut right = 0.0_f32;
        walk(&board.children()[1], 0.0, &mut |node, left| {
            if (node.size().width - 130.0).abs() < 1.0 {
                right = right.max(left + node.size().width);
            }
        });
        assert!(
            width - right < 40.0,
            "{page}: Pip ends at {right} of {width}"
        );
    }
}
