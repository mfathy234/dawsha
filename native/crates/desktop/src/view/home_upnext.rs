//! The Up next card on Home: the limit resets coming up, soonest first.

use crate::app::{App, Msg};
use crate::home_upnext::{count_text, up_next, when_text, Slot, SHOWN};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::view::panel::note;
use crate::view::widgets::bold;
use iced::widget::{column, row, text, Column, Container};
use iced::Element;

use super::home::{card, chip};

pub(super) fn upnext_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let now = now_millis();
    let slots = up_next(app.panel.accounts.view.as_ref(), now);
    let tone = if slots.is_empty() { p.text3 } else { p.working };
    let mut body = Column::new()
        .spacing(10)
        .push(chip(count_text(slots.len()), tone, p));
    if slots.is_empty() {
        body = body.push(note("No scheduled runs or limit resets.", p));
    }
    for (index, slot) in slots.iter().take(SHOWN).enumerate() {
        body = body.push(slot_view(slot, now, index == 0, p));
    }
    card("Up next", body, p)
}

fn slot_view(slot: &Slot, now: i64, first: bool, p: Palette) -> Element<'static, Msg> {
    let mut when = row![text(when_text(slot.at, now))
        .size(14)
        .font(bold())
        .color(p.text)]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    if first {
        when = when.push(chip("Next".to_string(), p.working, p));
    }
    column![
        when,
        text(slot.title.clone()).size(12).color(p.text),
        text(slot.sub.clone()).size(11).color(p.text3),
    ]
    .spacing(2)
    .into()
}
