//! The Needs you card on Home: the sessions waiting for the user, what each one asks and its quick replies. A reply is
//! typed into the pane only when its button is clicked.

use crate::app::{App, Msg};
use crate::home::card_state;
use crate::home::CardState;
use crate::home_needs::{needs_items, NeedsItem, NeedsRow, QuickReply};
use crate::pane::STATUS_TAIL_ROWS;
use crate::theme::Palette;
use crate::view::panel::note;
use crate::view::widgets::{bold, control, mark_view, primary};
use iced::widget::{button, column, row, text, Column, Container};
use iced::{Element, Font};

use super::home::card;

/// The most waiting sessions the card lists, as the Electron Home does.
const LIST_MAX: usize = 6;

pub(super) fn needs_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let items = needs_items(&needs_rows(app));
    let mut body = Column::new().spacing(12);
    if items.is_empty() {
        body = body.push(note("Nothing needs you right now.", p));
    }
    for item in items.iter().take(LIST_MAX) {
        body = body.push(needs_item(item, app.settings.theme, p));
    }
    card("Needs you", body, p)
}

fn needs_rows(app: &App) -> Vec<NeedsRow> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some())
        .map(|(index, pane)| {
            let lines = pane.reading_lines();
            let start = lines.len().saturating_sub(STATUS_TAIL_ROWS);
            NeedsRow {
                pane: index,
                title: pane.name.clone(),
                kind: pane.kind,
                waiting: card_state(pane.activity, pane.ended()) == CardState::Needs,
                tail: lines[start..].join("\n"),
            }
        })
        .collect()
}

fn needs_item(
    item: &NeedsItem,
    theme: crate::settings::Theme,
    p: Palette,
) -> Element<'static, Msg> {
    let replies = item.replies.iter().fold(row![].spacing(6), |list, reply| {
        let is_allow = *reply == QuickReply::Allow;
        let pane = item.pane;
        let bytes = reply.bytes();
        let label = reply.label();
        list.push(
            button(text(label).size(12))
                .padding([4, 10])
                .style(move |_, status| {
                    if is_allow {
                        primary(p, status)
                    } else {
                        control(p, status, false)
                    }
                })
                .on_press(Msg::HomeAnswer(pane, bytes)),
        )
    });
    column![
        row![
            mark_view(item.kind, theme),
            text(item.title.clone()).size(13).font(bold()).color(p.text),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center),
        text(item.prompt.clone())
            .size(11)
            .font(Font::MONOSPACE)
            .color(p.text2),
        replies,
    ]
    .spacing(6)
    .into()
}
