//! The Needs you card on Home: the sessions waiting for the user, what each one asks and its quick replies. A reply is
//! typed into the pane only when its button is clicked.

use crate::app::pages::{InboxMsg, PageMsg};
use crate::app::{App, Msg};
use crate::home::card_state;
use crate::home::{CardGroups, CardState};
use crate::home_needs::{needs_items, NeedsItem, NeedsRow, QuickReply};
use crate::home_peek::reading_tail;
use crate::pane::{status_tail, STATUS_TAIL_ROWS};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

use super::home_marks::agent_mark;

/// The most waiting sessions the card lists, as the Dawsha 1 Home does.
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
            .on_press(Msg::SetLayout(crate::app::Layout::Inbox))
            .into(),
    );
    tools
}

pub(super) fn needs_body(
    app: &App,
    groups: &CardGroups,
    height: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let rows = needs_rows(app);
    let items = needs_items(&rows);
    let mut body = Column::new().spacing(ui::tokens::SP3);
    let asked = super::orch::home_needs(app, &look);
    if items.is_empty() && asked.is_empty() {
        body = body.push(super::home_quiet::with_past(
            app,
            groups,
            "needs",
            "Nothing needs you right now.",
            height,
            p,
        ));
    }
    for question in asked {
        body = body.push(question);
    }
    for item in items.iter().take(LIST_MAX) {
        let Some(session) = app.panes.get(item.pane).map(|p| p.snapshot.session.0) else {
            continue;
        };
        let Some(tail) = rows.iter().find(|r| r.pane == item.pane).map(|r| &r.tail) else {
            continue;
        };
        // The reply is typed only while that session still shows this screen.
        let screen = crate::inbox_page::question(tail).screen;
        body = body.push(needs_item(
            &look,
            item,
            app.settings.theme,
            session,
            &screen,
        ));
    }
    body.into()
}

fn needs_rows(app: &App) -> Vec<NeedsRow> {
    app.panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some() && pane.mine.snooze.is_none())
        .map(|(index, pane)| {
            // Only a waiting session's screen is read.
            let waiting = card_state(pane.activity, pane.ended()) == CardState::Needs;
            let tail = if waiting {
                status_tail(&reading_tail(pane, STATUS_TAIL_ROWS))
            } else {
                String::new()
            };
            NeedsRow {
                pane: index,
                title: pane.name.clone(),
                kind: pane.kind,
                waiting,
                tail,
            }
        })
        .collect()
}

fn needs_item(
    look: &Look,
    item: &NeedsItem,
    theme: crate::settings::Theme,
    session: u64,
    screen: &str,
) -> Element<'static, Msg> {
    // Deny stands before Allow, as on the Dawsha 1 card.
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
            .on_press(Msg::Page(PageMsg::Inbox(InboxMsg::Answer(
                session,
                screen.to_string(),
                reply.clone(),
            ))))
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
    let pane = item.pane;
    let title = iced::widget::mouse_area(
        row![
            agent_mark(look, item.kind, theme),
            column![
                ui::fill_line(look, Role::CardTitle, Ink::Text, item.title.clone()),
                // In full: a command is never cut beside its Allow.
                ui::tc(look, Role::Secondary, Ink::Text3, item.prompt.clone())
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
    )
    .on_press(Msg::HomeOpen(item.pane))
    .interaction(iced::mouse::Interaction::Pointer);
    let title = ui::focus::stop(title).press(move || vec![Msg::HomeOpen(pane)]);
    column![title, replies].spacing(ui::tokens::SP2).into()
}
