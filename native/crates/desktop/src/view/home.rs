//! The Home board: the greeting and the counts of sessions by state, the session cards, Pip, today's work recap and the
//! usage. The numbers come from `home` and `home_data`; this file lays them out with the design system.

use crate::app::{App, Msg};
use crate::home::CardGroups;
use crate::theme::Palette;
use iced::widget::{column, container, responsive, row, Column, Container};
use iced::{Element, Length};

use super::home_day::day_card;
use super::home_limits::limits_card;
use super::home_needs::needs_card;
use super::home_ports::ports_card;
use super::home_pr::pr_card;
use super::home_upnext::upnext_card;

#[path = "home_recap.rs"]
mod recap;
#[path = "home_sessions.rs"]
mod sessions;

use self::recap::{recap_card, usage_card, week_card};
pub(super) use self::sessions::tone_of;
use self::sessions::{session_groups, sessions_card};
use super::home_board::{board_header, pip_anchor, welcome_card};

/// How many columns the board has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Columns {
    One,
    Two,
    Three,
}

/// Width below which three columns would leave a card only a few words per line.
const THREE_COLUMNS: f32 = 928.0;
/// Width below which two columns would do the same.
const TWO_COLUMNS: f32 = 608.0;

/// The columns that fit a board this wide, page padding included.
pub(super) fn columns_for(width: f32) -> Columns {
    if width >= THREE_COLUMNS {
        Columns::Three
    } else if width >= TWO_COLUMNS {
        Columns::Two
    } else {
        Columns::One
    }
}

pub(super) fn home_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = crate::ui::Look::new(p);
    responsive(move |size| {
        let groups = session_groups(app);
        let columns = columns_for(size.width);
        column![
            board_header(&groups, columns, p),
            crate::ui::page(&look, board(app, &groups, columns, p))
        ]
        .into()
    })
    .into()
}

/// The cards, placed for the number of columns.
fn board(app: &App, groups: &CardGroups, columns: Columns, p: Palette) -> Column<'static, Msg> {
    let gap = crate::ui::tokens::SP4;
    let welcome = welcome_card(app, groups, columns, p);
    let pip = pip_anchor(app, groups, columns, p);
    let left = column![limits_card(app, p), sessions_card(app, groups, p)].spacing(gap);
    let attention = column![needs_card(app, p), pr_card(app, p), upnext_card(app, p)].spacing(gap);
    // Usage sits under the recap: the ports list alone is as tall as both.
    let work = column![recap_card(app, p), week_card(app, p), usage_card(app, p)].spacing(gap);
    let ports = container(ports_card(app, p));
    let half = Length::FillPortion(6);
    match columns {
        Columns::Three => column![
            row![welcome, pip].spacing(gap),
            row![
                left.width(Length::FillPortion(3)),
                container(day_card(app, p)).width(half),
                attention.width(Length::FillPortion(3)),
            ]
            .spacing(gap),
            row![work.width(half), ports.width(half)].spacing(gap),
        ],
        Columns::Two => column![
            welcome,
            pip,
            row![left.width(half), attention.width(half)].spacing(gap),
            day_card(app, p),
            row![work.width(half), ports.width(half)].spacing(gap),
        ],
        // What needs the person comes first when everything is one long list.
        Columns::One => column![welcome, pip, attention, left, day_card(app, p), work, ports],
    }
    .spacing(gap)
}

pub(super) fn card(
    title: &'static str,
    body: Column<'static, Msg>,
    p: Palette,
) -> Container<'static, Msg> {
    crate::ui::card_headed(&crate::ui::Look::new(p), title, vec![], body).width(Length::Fill)
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
