//! The Up next card on Home: the limit resets coming up, soonest first.

use super::home_scheduled::project_name;
use crate::app::{App, Msg};
use crate::automation::schedules::agent_label;
use crate::home_scheduled::coming;
use crate::home_upnext::{count_text, up_next, when_text, with_runs, Slot, SHOWN};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, dash, Ink, Look, Role, Tone};
use iced::widget::{column, row, Column, Row};
use iced::{Element, Length};

/// The most of a slot's title that decides whether two stand side by side.
const TITLE_ROOM: f32 = 150.0;

fn slots(app: &App, now: i64) -> Vec<Slot> {
    let runs = coming(&app.settings.automation, now, &chrono::Local)
        .into_iter()
        .map(|(at, schedule)| Slot {
            at,
            title: schedule.name.clone(),
            sub: format!(
                "{} · {}",
                project_name(app, &schedule.project),
                agent_label(schedule.agent)
            ),
        })
        .collect();
    with_runs(up_next(app.panel.accounts.view.as_ref(), now), runs)
}

/// Whether the accounts were read and nothing is coming up.
pub(super) fn is_empty(app: &App) -> bool {
    app.panel.accounts.view.is_some() && slots(app, now_millis()).is_empty()
}

pub(super) fn upnext_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let count = slots(app, now_millis()).len();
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
    let slots = slots(app, now);
    let accounts = &app.panel.accounts;
    if slots.is_empty() && accounts.busy && accounts.view.is_none() {
        return ui::card_loading(&look, ui::Shape::Lines);
    }
    if slots.is_empty() {
        return ui::empty_line(&look, "No scheduled runs or limit resets.");
    }
    let shown: Vec<Slot> = slots.into_iter().take(SHOWN).collect();
    // Two slots stand side by side only while both titles can be read whole.
    let widest = shown
        .iter()
        .map(|slot| ui::text_width(&slot.title, Role::Body, None).min(TITLE_ROOM))
        .fold(0.0, f32::max);
    iced::widget::responsive(move |size| {
        let views = shown
            .iter()
            .enumerate()
            .map(|(index, slot)| slot_view(&look, slot, now, index == 0));
        if (size.width - ui::tokens::SP2) / 2.0 - 2.0 * ui::tokens::SP3 >= widest {
            views
                .fold(Row::new().spacing(ui::tokens::SP2), |list, view| {
                    list.push(view)
                })
                .into()
        } else {
            views
                .fold(Column::new().spacing(ui::tokens::SP2), |list, view| {
                    list.push(view)
                })
                .into()
        }
    })
    .height(Length::Shrink)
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
