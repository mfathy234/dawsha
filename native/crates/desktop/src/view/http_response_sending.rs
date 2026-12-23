//! A send under way: its bar over the response it replaces.

use super::{answered, meta};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::http_kit::{self, Hue};
use crate::ui::{self, http_buttons, Ink, Look, Role};
use iced::widget::{column, opaque, stack, Space};
use iced::{Element, Length};

/// The bar of a send under way, over the response it replaces, dimmed and out of reach.
pub(super) fn sending<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let line = |width| ui::skeleton(look, Length::Fixed(width), 10.0);
    let elapsed = state
        .results
        .sent_at
        .map_or(0.0, |at| at.elapsed().as_secs_f64());
    let bar = meta(
        look,
        vec![
            http_kit::hued(look, Hue::Blue, "Sending…"),
            ui::line(look, Role::MonoSm, Ink::Text2, format!("{elapsed:.1} s")).into(),
            Space::new().width(Length::Fill).into(),
            http_buttons::quiet(
                look,
                None,
                "Cancel",
                Some("Esc"),
                false,
                Msg::Http(HttpMsg::CancelSend),
            ),
        ],
    );
    let previous = state
        .response
        .as_ref()
        .filter(|response| response["error"].is_null());
    let below: Element<'a, Msg> = match previous {
        Some(response) => {
            let veil = look.p.well.scale_alpha(0.55);
            stack![
                answered(state, look, response),
                opaque(
                    http_kit::fill(veil, 0.0, Space::new().height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                ),
            ]
            .height(Length::Fill)
            .into()
        }
        None => column![line(220.0), line(300.0), line(260.0), line(180.0)]
            .spacing(ui::tokens::SP3)
            .padding(ui::tokens::SP3)
            .into(),
    };
    column![bar, below].into()
}
