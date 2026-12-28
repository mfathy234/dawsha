//! The "While you were away" card at the top of Home.

use crate::app::away_card::{shown, AwayMsg, NeedRow, Row, Shown};
use crate::app::{App, Msg};
use crate::away_card::{headline, summary, waits};
use crate::home_needs::QuickReply;
use crate::theme::Palette;
use crate::ui::tokens::{R_CARD, R_TILE, SP1, SP2, SP3, SP4, SP6};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::gradient::Linear;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, Column};
use iced::{Alignment, Background, Border, Degrees, Element, Gradient, Length, Padding};

use super::super::home_edit::remove_tool;
use super::super::home_marks::agent_mark;

/// From this width the three columns stand side by side.
const SIDE_BY_SIDE: f32 = 760.0;
/// The most waiting sessions and rows one column lists.
const NEEDS_SHOWN: usize = 3;
const ROWS_SHOWN: usize = 5;

fn send(message: AwayMsg) -> Msg {
    Msg::Away(message)
}

/// Nothing when it was taken off Home, or when there is nothing to tell and Home is not being customized.
pub(super) fn away_card(app: &App, width: f32, p: Palette) -> Option<Element<'static, Msg>> {
    if !app.settings.home_layout.has("away") {
        return None;
    }
    let look = Look::new(p);
    let editing = app.home.board.editing;
    let remove = editing.then(|| remove_tool("away", app.settings.pip.who, p));
    let shown = shown(app);
    let Some(card) = app
        .settings
        .away_card
        .as_ref()
        .filter(|_| !shown.is_empty())
    else {
        let words = "While you were away shows here after you have been away.";
        let line =
            row![container(ui::tc(&look, Role::Body, Ink::Text2, words)).width(Length::Fill)]
                .push(remove)
                .spacing(SP2)
                .align_y(Alignment::Center);
        return editing.then(|| spaced(ui::card(&look, line).width(Length::Fill).into()));
    };
    let words = column![
        ui::t(&look, Role::Display, headline(shown.waiting())),
        ui::tc(
            &look,
            Role::Body,
            Ink::Text2,
            summary(
                card,
                crate::app::pages::cost_links::away(app, card.from, card.until)
            )
        ),
    ]
    .width(Length::Fill);
    let head = row![
        words,
        ui::btn(&look, Kind::Default, "Got it").on_press(send(AwayMsg::GotIt))
    ]
    .push(remove)
    .spacing(SP2)
    .align_y(Alignment::Center);
    let body = column![head, columns(app, &look, shown, width >= SIDE_BY_SIDE)].spacing(SP4);
    Some(spaced(hero(&look, body.into())))
}

fn spaced(card: Element<'static, Msg>) -> Element<'static, Msg> {
    container(card)
        .width(Length::Fill)
        .padding(Padding {
            bottom: SP4,
            ..Padding::ZERO
        })
        .into()
}

fn hero(look: &Look, content: Element<'static, Msg>) -> Element<'static, Msg> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([20.0, SP6]))
        .style(move |_| {
            let gradient = Linear::new(Degrees(120.0))
                .add_stop(0.0, look.needs_soft)
                .add_stop(0.6, look.card_fill());
            container::Style {
                background: Some(Background::Gradient(Gradient::Linear(gradient))),
                border: Border {
                    color: look.line,
                    width: 1.0,
                    radius: (R_CARD + 2.0).into(),
                },
                ..container::Style::default()
            }
        })
        .into()
}

/// The columns that have something; an empty one is left out.
fn columns(app: &App, look: &Look, shown: Shown, wide: bool) -> Element<'static, Msg> {
    let mut parts: Vec<(u16, Element<'static, Msg>)> = Vec::new();
    if !shown.needs.is_empty() {
        parts.push((5, needs(app, look, shown.needs)));
    }
    if !shown.wrong.is_empty() {
        parts.push((4, wrong(look, shown.wrong)));
    }
    if !shown.done.is_empty() {
        parts.push((4, done(look, shown.done)));
    }
    if wide {
        parts
            .into_iter()
            .fold(row![].spacing(SP4), |line, (share, part)| {
                line.push(container(part).width(Length::FillPortion(share)))
            })
            .into()
    } else {
        parts
            .into_iter()
            .fold(Column::new().spacing(SP4), |list, (_, part)| {
                list.push(part)
            })
            .into()
    }
}

fn card(look: &Look, body: Column<'static, Msg>) -> Element<'static, Msg> {
    ui::card(look, body.spacing(SP3)).width(Length::Fill).into()
}

fn title(look: &Look, words: &'static str) -> Element<'static, Msg> {
    ui::t(look, Role::CardTitle, words).into()
}

fn more(look: &Look, hidden: usize) -> Option<Element<'static, Msg>> {
    (hidden > 0).then(|| {
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("and {hidden} more"),
        )
        .into()
    })
}

fn needs(app: &App, look: &Look, rows: Vec<NeedRow>) -> Element<'static, Msg> {
    let hidden = rows.len().saturating_sub(NEEDS_SHOWN);
    rows.into_iter()
        .take(NEEDS_SHOWN)
        .fold(Column::new().spacing(SP3), |list, one| {
            list.push(need(app, look, one))
        })
        .push(more(look, hidden))
        .into()
}

fn need(app: &App, look: &Look, one: NeedRow) -> Element<'static, Msg> {
    let waited = one
        .answered
        .is_none()
        .then(|| ui::tc(look, Role::Secondary, Ink::Text3, waits(one.waited)));
    let head = row![
        agent_mark(look, one.kind, app.settings.theme),
        ui::fill_line(look, Role::CardTitle, Ink::Text, one.name.clone()),
    ]
    .push(waited)
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut body = column![head];
    if let Some(answered) = one.answered {
        let words = ui::tc(look, Role::Body, Ink::Text2, answered.words());
        return card(look, body.push(words));
    }
    let open = ui::btn(look, Kind::Ghost, "Open").on_press(send(AwayMsg::Open(one.target.clone())));
    let (Some(question), crate::away_card::Target::Session(session)) = (one.question, one.target)
    else {
        let words = ui::t(look, Role::Body, one.words)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill);
        return card(look, body.push(words).push(open));
    };
    match question.ask.command {
        Some(command) => {
            body = body
                .push(ui::t(look, Role::Body, "Asks to run this command:"))
                .push(code(look, command));
        }
        None => {
            body = body.push(
                ui::t(look, Role::Body, question.ask.words)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            );
        }
    }
    let screen = question.screen;
    let numbered = matches!(
        question.ask.replies.first(),
        Some(QuickReply::Choice { .. })
    );
    let replies = question.ask.replies.into_iter().map(|reply| {
        let kind = if reply == QuickReply::Allow {
            Kind::Primary
        } else {
            Kind::Default
        };
        ui::btn(look, kind, reply.label()).on_press(send(AwayMsg::Answer(
            session,
            screen.clone(),
            reply,
        )))
    });
    if numbered {
        let choices = replies.fold(Column::new().spacing(SP1), |list, button| list.push(button));
        return card(look, body.push(choices).push(open));
    }
    let buttons = replies.fold(row![].spacing(SP2), |line, button| line.push(button));
    card(look, body.push(buttons.push(open).wrap()))
}

fn code(look: &Look, command: String) -> Element<'static, Msg> {
    let fill = look.p.well;
    container(
        ui::t(look, Role::Mono, command)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(Padding::from([10.0, 14.0]))
    .style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: R_TILE.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

fn wrong(look: &Look, rows: Vec<Row>) -> Element<'static, Msg> {
    let hidden = rows.len().saturating_sub(ROWS_SHOWN);
    let list =
        rows.into_iter()
            .take(ROWS_SHOWN)
            .fold(column![title(look, "Went wrong")], |list, one| {
                list.push(
                    row![
                        ui::icon_ink(look, icons::CIRCLE_ALERT, ui::tokens::ICON_MD, Ink::Danger),
                        column![
                            ui::t(look, Role::Body, one.title)
                                .wrapping(Wrapping::WordOrGlyph)
                                .width(Length::Fill),
                            ui::tc(look, Role::Secondary, Ink::Text3, one.about),
                        ]
                        .width(Length::Fill),
                    ]
                    .spacing(SP2),
                )
            });
    let fix = ui::btn(look, Kind::Default, "Plan a fix").on_press(send(AwayMsg::PlanFix));
    card(look, list.push(more(look, hidden)).push(fix))
}

fn done(look: &Look, rows: Vec<Row>) -> Element<'static, Msg> {
    let hidden = rows.len().saturating_sub(ROWS_SHOWN);
    let list =
        rows.into_iter()
            .take(ROWS_SHOWN)
            .fold(column![title(look, "Got done")], |list, one| {
                list.push(
                    ui::list_row(look, one.title)
                        .lead(ui::Lead::Element(done_mark(look)))
                        .plain(Ink::Text)
                        .compact()
                        .trailing(ui::icon_ink(
                            look,
                            icons::CHEVRON_RIGHT,
                            ui::tokens::ICON_MD,
                            Ink::Text3,
                        ))
                        .on_press(send(AwayMsg::Open(one.target))),
                )
            });
    card(look, list.push(more(look, hidden)))
}

fn done_mark(look: &Look) -> Element<'static, Msg> {
    ui::icon_ink(look, icons::CIRCLE_CHECK, ui::tokens::ICON_MD, Ink::Done)
}
