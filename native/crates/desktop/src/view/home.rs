//! The Home board: the greeting and the counts of sessions by state, the session cards, Pip, today's work recap and the
//! usage. The numbers come from `home` and `home_data`; this file only draws them in Quiet Slate.

use crate::app::{App, Msg};
use crate::home::CardGroups;
use crate::theme::{Palette, RADIUS_POP};
use iced::widget::{button, column, container, row, text, Column, Container, Space};
use iced::{Border, Color, Element, Length, Padding};

use super::home_day::day_card;
use super::home_limits::limits_card;
use super::home_needs::needs_card;
use super::home_ports::ports_card;
use super::home_pr::pr_card;
use super::home_upnext::upnext_card;
use super::panel::note;
use super::widgets::{mark_view, row_style};

#[path = "home_recap.rs"]
mod recap;
#[path = "home_sessions.rs"]
mod sessions;

use self::recap::{recap_card, usage_card};
pub(super) use self::sessions::{chip, tone_of};
use self::sessions::{session_groups, sessions_card};
use super::home_board::{board_header, pip_anchor, welcome_card};

pub(super) fn home_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = crate::ui::Look::new(p);
    let groups = session_groups(app);
    let gap = crate::ui::tokens::SP4;
    let attention = column![needs_card(app, p), pr_card(app, p), upnext_card(app, p)]
        .spacing(gap)
        .width(Length::FillPortion(3));
    let body = column![
        row![welcome_card(app, &groups, p), pip_anchor(app, &groups, p)].spacing(gap),
        row![
            column![limits_card(app, p), sessions_card(app, &groups, p)]
                .spacing(gap)
                .width(Length::FillPortion(3)),
            container(day_card(app, p)).width(Length::FillPortion(6)),
            attention,
        ]
        .spacing(gap),
        row![
            recap_card(app, p).width(Length::FillPortion(6)),
            container(column![ports_card(app, p), usage_card(app, p)].spacing(gap))
                .width(Length::FillPortion(6))
        ]
        .spacing(gap),
    ]
    .spacing(gap);
    column![board_header(&groups, p), crate::ui::page(&look, body)].into()
}

pub(super) fn card(
    title: &'static str,
    body: Column<'static, Msg>,
    p: Palette,
) -> Container<'static, Msg> {
    crate::ui::card_headed(&crate::ui::Look::new(p), title, vec![], body).width(Length::Fill)
}

pub(super) fn rounded(color: Color) -> Border {
    Border {
        color,
        width: 1.0,
        radius: RADIUS_POP.into(),
    }
}
