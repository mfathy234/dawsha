//! The Home board: the greeting and the counts of sessions by state, the session cards, Pip, today's work recap and the
//! usage. The numbers come from `home` and `home_data`; this file only draws them in Quiet Slate.

use crate::app::{App, Msg};
use crate::home::CardGroups;
use crate::theme::{Palette, GAP, RADIUS_POP};
use chrono::{Local, Timelike};
use iced::widget::{button, column, container, row, scrollable, text, Column, Container, Space};
use iced::{Border, Color, Element, Length, Padding};

use super::home_day::day_card;
use super::home_limits::limits_card;
use super::home_needs::needs_card;
use super::home_ports::ports_card;
use super::home_pr::pr_card;
use super::home_upnext::upnext_card;
use super::panel::note;
use super::widgets::{bold, mark_view, row_style, surface};

#[path = "home_pip.rs"]
mod pip_card;
#[path = "home_recap.rs"]
mod recap;
#[path = "home_sessions.rs"]
mod sessions;

use self::pip_card::pip_card;
use self::recap::{recap_card, usage_card};
pub(super) use self::sessions::{chip, tone_of};
use self::sessions::{header, session_groups, sessions_card};

pub(super) fn home_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let groups = session_groups(app);
    let body = column![
        header(&groups, p),
        row![
            sessions_card(app, &groups, p).width(Length::FillPortion(3)),
            pip_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
        row![
            limits_card(app, p).width(Length::FillPortion(3)),
            upnext_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
        day_card(app, p),
        ports_card(app, p),
        row![
            needs_card(app, p).width(Length::FillPortion(3)),
            pr_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
        row![
            recap_card(app, p).width(Length::FillPortion(3)),
            usage_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
    ]
    .spacing(GAP)
    .padding(Padding::from(20.0));
    scrollable(body)
        .spacing(10.0)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub(super) fn card(
    title: &'static str,
    body: Column<'static, Msg>,
    p: Palette,
) -> Container<'static, Msg> {
    container(column![text(title).size(13).font(bold()).color(p.text), body].spacing(12))
        .padding(14)
        .width(Length::Fill)
        .style(move |_| surface(p.surface, Some(rounded(p.line))))
}

pub(super) fn rounded(color: Color) -> Border {
    Border {
        color,
        width: 1.0,
        radius: RADIUS_POP.into(),
    }
}
