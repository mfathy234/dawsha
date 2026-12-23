//! The Timeline tab: what the session did, newest at the bottom, with filters and a search.

use crate::app::session_timeline::{clock, Filter, TimelineMsg};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_timeline::timeline::{TimelineEvent, TimelineKind};
use iced::widget::{column, row, Column, Row};
use iced::{Alignment, Element, Length};

/// The newest events drawn; older ones are reached by searching.
const SHOWN: usize = 300;

fn send(message: TimelineMsg) -> Msg {
    Msg::Timeline(message)
}

fn event_row<'a>(look: &Look, event: &TimelineEvent) -> Element<'a, Msg> {
    let (icon, ink) = match event.kind {
        TimelineKind::Prompt => (icons::CHEVRON_RIGHT, Ink::Accent),
        TimelineKind::Reply => (icons::INFO, Ink::Text2),
        TimelineKind::Read => (icons::FILE, Ink::Text3),
        TimelineKind::Edit => (icons::DIFF, Ink::Text2),
        TimelineKind::Command => (icons::TERMINAL, Ink::Text2),
        TimelineKind::Test if event.ok == Some(false) => (icons::CIRCLE_ALERT, Ink::Danger),
        TimelineKind::Test => (icons::CIRCLE_CHECK, Ink::Done),
        TimelineKind::Error => (icons::CIRCLE_ALERT, Ink::Danger),
        TimelineKind::Approval => (icons::CIRCLE_CHECK, Ink::Needs),
    };
    row![
        ui::icon_ink(look, icon, ui::tokens::ICON_MD, ink),
        column![
            ui::tc(look, Role::Body, Ink::Text, event.text.clone()).width(Length::Fill),
            ui::line(look, Role::Caption, Ink::Text3, clock(event.at)),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

pub(super) fn timeline_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.timeline;
    let filters = Row::with_children(Filter::ALL.into_iter().map(|(filter, label)| {
        let kind = if state.filter == filter {
            Kind::Default
        } else {
            Kind::Ghost
        };
        ui::btn(&look, kind, label)
            .size(ui::Size::Sm)
            .on_press(send(TimelineMsg::Filter(filter)))
            .into()
    }))
    .spacing(ui::tokens::SP_H)
    .wrap();
    let search = ui::field(&look, "Search the timeline", state.search.clone())
        .on_input(|text| send(TimelineMsg::Search(text)));
    let events = state.shown();
    let mut list = Column::new().spacing(ui::tokens::SP3);
    if events.is_empty() {
        let words = if state.events.is_empty() {
            "Nothing yet. It fills in after your first message."
        } else {
            "Nothing matches."
        };
        list = list.push(ui::empty_line(&look, words));
    }
    let skipped = events.len().saturating_sub(SHOWN);
    if skipped > 0 {
        list = list.push(ui::tc(
            &look,
            Role::Caption,
            Ink::Text3,
            format!("{skipped} earlier events are not listed."),
        ));
    }
    for event in &events[skipped..] {
        list = list.push(event_row(&look, event));
    }
    let export = ui::btn(&look, Kind::Default, "Export as Markdown")
        .size(ui::Size::Sm)
        .on_press_maybe((!events.is_empty()).then(|| send(TimelineMsg::Export)));
    column![filters, search, list, export]
        .spacing(ui::tokens::SP3)
        .align_x(Alignment::Start)
        .into()
}
