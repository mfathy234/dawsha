//! The Up next card on Home: the limit resets coming up, soonest first.

use crate::app::{App, Msg};
use crate::home_upnext::{count_text, up_next, when_text, Slot, SHOWN};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role, Tone};
use iced::widget::{column, row, Row};
use iced::{Element, Length};

pub(super) fn upnext_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let count = up_next(app.panel.accounts.view.as_ref(), now_millis()).len();
    let tone = if count == 0 {
        Tone::Muted
    } else {
        Tone::Accent
    };
    vec![ui::chip(&Look::new(p), tone, count_text(count)).into()]
}

pub(super) fn upnext_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = now_millis();
    let slots = up_next(app.panel.accounts.view.as_ref(), now);
    if slots.is_empty() {
        return ui::empty_line(&look, "No scheduled runs or limit resets.");
    }
    slots
        .iter()
        .take(SHOWN)
        .enumerate()
        .fold(
            Row::new().spacing(ui::tokens::SP2),
            |list, (index, slot)| list.push(slot_view(&look, slot, now, index == 0)),
        )
        .into()
}

fn slot_view(look: &Look, slot: &Slot, now: i64, first: bool) -> Element<'static, Msg> {
    let mut when = row![ui::t(look, Role::DialogTitle, when_text(slot.at, now))]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    if first {
        when = when.push(ui::chip(look, Tone::Accent, "Next").size(ui::ChipSize::Sm));
    }
    let body = column![
        when,
        ui::fill_line(look, Role::Body, Ink::Text, slot.title.clone()),
        ui::fill_line(look, Role::Secondary, Ink::Text3, slot.sub.clone())
    ]
    .spacing(2)
    .width(Length::Fill);
    dash::slot_box(look, body, first)
}
