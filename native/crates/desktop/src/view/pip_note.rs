//! What Pip is saying: a small card over Pip, or in the bottom corner where Pip has a card of its own.

use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use iced::widget::{column, container, Row};
use iced::{Element, Length, Padding};

const WIDTH: f32 = 270.0;

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let note = app.pip_life.note.as_ref()?;
    let look = Look::new(p);
    let mut body = column![].spacing(SP2);
    if let Some(title) = &note.title {
        body = body.push(ui::t(&look, Role::CardTitle, title.clone()));
    }
    for line in &note.lines {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Text2, line.clone()));
    }
    if !note.actions.is_empty() {
        let buttons = note.actions.iter().enumerate().fold(
            Row::new().spacing(6),
            |list, (index, (label, act))| {
                let kind = if index == 0 && note.actions.len() > 1 {
                    Kind::Primary
                } else {
                    Kind::Default
                };
                list.push(
                    ui::btn(&look, kind, ui::fit_text(label, 22))
                        .size(ui::Size::Sm)
                        .on_press(Msg::PipNote(act.clone())),
                )
            },
        );
        body = body.push(buttons.wrap());
    }
    let card = ui::menu(
        &look,
        WIDTH,
        vec![container(body).padding(Padding::from([SP2, SP3])).into()],
    );
    let size = app.settings.pip.size.pixels();
    let placed = container(card).width(Length::Fill).height(Length::Fill);
    if !super::pip_floats(app.layout) {
        return Some(
            placed
                .padding(16.0)
                .align_right(Length::Fill)
                .align_bottom(Length::Fill)
                .into(),
        );
    }
    let (left, top) = app.pip_life.walk.map_or_else(
        || crate::app::pip_life::corner(app),
        |walk| walk.at(std::time::Instant::now(), app.reduced_motion),
    );
    // The card's right edge stands over Pip's, kept inside the window.
    let right = (app.window.width - (left + size))
        .min(app.window.width - WIDTH - 8.0)
        .max(8.0);
    Some(
        placed
            .padding(Padding {
                right,
                bottom: (app.window.height - top + SP2).max(8.0),
                ..Padding::ZERO
            })
            .align_right(Length::Fill)
            .align_bottom(Length::Fill)
            .into(),
    )
}
