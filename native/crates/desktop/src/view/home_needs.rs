//! The Needs you card on Home: the sessions waiting for the user, what each one asks and its quick replies. A reply is
//! typed into the pane only when its button is clicked.

use crate::app::clips::NotesMsg;
use crate::app::{App, Msg};
use crate::home::card_state;
use crate::home::CardState;
use crate::home_needs::{needs_items, NeedsItem, NeedsRow, QuickReply};
use crate::pane::STATUS_TAIL_ROWS;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

use super::home_marks::agent_mark;

/// The most waiting sessions the card lists, as the Electron Home does.
const LIST_MAX: usize = 6;

pub(super) fn needs_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    let waiting = needs_items(&needs_rows(app)).len();
    let mut tools = Vec::new();
    if waiting > 0 {
        tools.push(ui::chip(&look, Tone::Needs, waiting.to_string()).into());
    }
    tools.push(
        ui::btn(&look, Kind::Ghost, "Inbox")
            .size(ui::Size::Sm)
            .on_press(Msg::Notes(NotesMsg::Toggle))
            .into(),
    );
    tools
}

pub(super) fn needs_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let items = needs_items(&needs_rows(app));
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if items.is_empty() {
        body = body.push(ui::empty_line(&look, "Nothing needs you right now."));
    }
    for item in items.iter().take(LIST_MAX) {
        body = body.push(needs_item(&look, item, app.settings.theme));
    }
    body.into()
}

fn needs_rows(app: &App) -> Vec<NeedsRow> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some() && pane.mine.snooze.is_none())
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
    // Deny stands before Allow, as on the Electron card.
    let mut ordered = item.replies.clone();
    if ordered.first() == Some(&QuickReply::Allow) {
        ordered.reverse();
    }
    let numbered = matches!(ordered.first(), Some(QuickReply::Choice { .. }));
    let replies = ordered.iter().map(|reply| {
        let kind = if *reply == QuickReply::Allow {
            Kind::Primary
        } else {
            Kind::Default
        };
        ui::btn(look, kind, reply.label())
            .size(ui::Size::Sm)
            .on_press(Msg::HomeAnswer(item.pane, reply.bytes()))
    });
    let replies: Element<'static, Msg> = if numbered {
        replies
            .fold(Column::new().spacing(ui::tokens::SP1), |list, button| {
                list.push(button)
            })
            .into()
    } else {
        replies
            .fold(row![].spacing(6), |list, button| list.push(button))
            .into()
    };
    let title = iced::widget::mouse_area(
        row![
            agent_mark(look, item.kind, theme),
            column![
                ui::fill_line(look, Role::CardTitle, Ink::Text, item.title.clone()),
                ui::fill_line(look, Role::Secondary, Ink::Text3, item.prompt.clone()),
            ]
            .width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
    )
    .on_press(Msg::HomeOpen(item.pane))
    .interaction(iced::mouse::Interaction::Pointer);
    column![title, replies].spacing(ui::tokens::SP2).into()
}
