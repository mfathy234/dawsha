//! The Needs you card on Home: the sessions waiting for the user, what each one asks and its quick replies. A reply is
//! typed into the pane only when its button is clicked.

use crate::app::{App, Msg};
use crate::home::card_state;
use crate::home::CardState;
use crate::home_needs::{needs_items, NeedsItem, NeedsRow, QuickReply};
use crate::pane::STATUS_TAIL_ROWS;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, row, Column, Container};
use iced::Element;

use super::home::card;
use super::home_marks::agent_mark;

/// The most waiting sessions the card lists, as the Electron Home does.
const LIST_MAX: usize = 6;

pub(super) fn needs_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = Look::new(p);
    let items = needs_items(&needs_rows(app));
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if items.is_empty() {
        body = body.push(ui::empty_line(&look, "Nothing needs you right now."));
    }
    for item in items.iter().take(LIST_MAX) {
        body = body.push(needs_item(&look, item, app.settings.theme));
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
    look: &Look,
    item: &NeedsItem,
    theme: crate::settings::Theme,
) -> Element<'static, Msg> {
    let replies = item
        .replies
        .iter()
        .fold(row![].spacing(ui::tokens::SP2), |list, reply| {
            let kind = if *reply == QuickReply::Allow {
                Kind::Primary
            } else {
                Kind::Default
            };
            list.push(
                ui::btn(look, kind, reply.label())
                    .size(ui::Size::Sm)
                    .on_press(Msg::HomeAnswer(item.pane, reply.bytes())),
            )
        });
    column![
        row![
            agent_mark(look, item.kind, theme),
            ui::t(look, Role::CardTitle, item.title.clone())
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
        ui::tc(look, Role::MonoSm, Ink::Text2, item.prompt.clone()),
        replies,
    ]
    .spacing(ui::tokens::SP2)
    .into()
}
