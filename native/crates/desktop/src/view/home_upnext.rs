//! The Up next card on Home: the limit resets coming up, soonest first.

use crate::app::{App, Msg};
use crate::home_upnext::{count_text, up_next, when_text, Slot, SHOWN};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role, Tone};
use iced::widget::{column, row, Column, Container};
use iced::Element;

use super::home::card;

pub(super) fn upnext_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = Look::new(p);
    let now = now_millis();
    let slots = up_next(app.panel.accounts.view.as_ref(), now);
    let tone = if slots.is_empty() {
        Tone::Muted
    } else {
        Tone::Accent
    };
    let mut body =
        Column::new()
            .spacing(ui::tokens::SP3)
            .push(ui::chip(&look, tone, count_text(slots.len())));
    if slots.is_empty() {
        body = body.push(ui::empty_line(&look, "No scheduled runs or limit resets."));
    }
    for (index, slot) in slots.iter().take(SHOWN).enumerate() {
        body = body.push(slot_view(&look, slot, now, index == 0));
    }
    card("Up next", body, p)
}

fn slot_view(look: &Look, slot: &Slot, now: i64, first: bool) -> Element<'static, Msg> {
    let mut when = row![ui::t(look, Role::SectionTitle, when_text(slot.at, now))]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if first {
        when = when.push(ui::chip(look, Tone::Accent, "Next").size(ui::ChipSize::Sm));
    }
    column![
        when,
        ui::t(look, Role::Body, slot.title.clone()),
        ui::tc(look, Role::Secondary, Ink::Text3, slot.sub.clone())
    ]
    .spacing(2)
    .into()
}
