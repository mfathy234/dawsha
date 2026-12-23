//! A Mermaid block drawn as a picture, with its source, copy and save, and the large view.

use super::{msg, Draw};
use crate::app::chat_view::ChatViewMsg;
use crate::app::{App, Msg};
use crate::chat_view_state::Diagram;
use crate::ui::{self, chat_rows, Ink, Look, Role};
use iced::widget::{column, row};
use iced::{Element, Size};

const STAGE_WIDTH: f32 = 690.0;
const LARGE_WIDTH: f32 = 1100.0;

/// The picture of a block, or its source with why it could not be drawn; None for ordinary code.
pub(super) fn block(draw: &Draw<'_>, lang: &str, source: &str) -> Option<Element<'static, Msg>> {
    if !lang.eq_ignore_ascii_case("mermaid") {
        return None;
    }
    let look = &draw.look;
    let view = &draw.app.chat.view;
    let drawn = view.diagrams.get(&(!look.light, source.to_string()))?;
    let key = format!("d:{source}");
    let show_source = view.open.contains(&key);
    let copy = chat_rows::text_link(
        look,
        "Copy".into(),
        msg(ChatViewMsg::Copy(source.to_string())),
    );
    match drawn {
        Diagram::Drawing => None,
        Diagram::Failed(error) => {
            let note = format!("Could not draw this diagram: {error}");
            let note = ui::tc(look, Role::Secondary, Ink::Text2, note);
            Some(
                column![source_block(look, source), note, copy]
                    .spacing(ui::tokens::SP1)
                    .into(),
            )
        }
        Diagram::Drawn(picture, width) => {
            let width = width.min(STAGE_WIDTH);
            let stage: Element<'static, Msg> = if show_source {
                source_block(look, source)
            } else {
                let open = msg(ChatViewMsg::DiagramOpen(source.to_string()));
                let picture = ui::chat_rows::picture(picture.clone(), width);
                ui::content_button(
                    look,
                    ui::Kind::Ghost,
                    chat_rows::thread_block(look, picture),
                    open,
                )
            };
            let toggle = if show_source { "Diagram" } else { "Source" };
            let bar = row![
                iced::widget::space::horizontal(),
                chat_rows::text_link(look, toggle.into(), msg(ChatViewMsg::Toggle(key))),
                copy,
                chat_rows::text_link(
                    look,
                    "Save".into(),
                    msg(ChatViewMsg::DiagramSave(source.to_string()))
                ),
            ]
            .spacing(ui::tokens::SP3);
            Some(column![stage, bar].spacing(ui::tokens::SP1).into())
        }
    }
}

fn source_block(look: &Look, source: &str) -> Element<'static, Msg> {
    let words = ui::t(look, Role::MonoSm, source.to_string());
    chat_rows::thread_block(look, words)
}

/// The diagram large over the window; Esc or a click outside closes it.
pub(super) fn large<'a>(app: &App, look: Look) -> Option<Element<'a, Msg>> {
    let source = app.chat.view.large_diagram.as_ref()?;
    let Some(Diagram::Drawn(picture, width)) =
        app.chat.view.diagrams.get(&(!look.light, source.clone()))
    else {
        return None;
    };
    let (picture, width) = (picture.clone(), *width);
    Some(
        iced::widget::responsive(move |window: Size| {
            let wide = (window.width - ui::tokens::SP8 * 2.0).min(LARGE_WIDTH);
            let shown = (width * 2.0).min(wide - ui::tokens::SP6 * 2.0);
            let head = row![
                ui::t(&look, Role::Label, "Diagram"),
                iced::widget::space::horizontal(),
                ui::btn(&look, ui::Kind::Ghost, "Close").on_press(msg(ChatViewMsg::DiagramClose)),
            ];
            let stage = ui::scroll_fit(
                &look,
                ui::chat_rows::picture(picture.clone(), shown),
                window.height - ui::tokens::SP8 * 4.0,
            );
            ui::modal(
                &look,
                iced::widget::space(),
                ui::dialog_card(&look, wide, column![head, stage].spacing(ui::tokens::SP3)),
                msg(ChatViewMsg::DiagramClose),
            )
        })
        .into(),
    )
}
