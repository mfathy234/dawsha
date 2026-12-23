//! What stands between the thread and the box: the plan above it, and a question, a menu, an approval, a usage limit or a
//! kept message under it.

use crate::app::{App, ComposeMsg, DockMsg, Msg};
use crate::chat_compose::{Ask, Limit, Pending};
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use dawsha_core::ids::SessionId;
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Element, Length};

const PLAN_METER: f32 = 80.0;
const PLAN_HEIGHT: f32 = 180.0;
const ASK_HEIGHT: f32 = 260.0;

/// The agent's checklist as one line; it hides when it is empty or all done.
pub(super) fn plan(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let compose = &app.chat.compose;
    let total = compose.plan.len();
    let done = compose
        .plan
        .iter()
        .filter(|line| line.status == "completed")
        .count();
    if total == 0 || done == total {
        return None;
    }
    let now = compose
        .plan
        .iter()
        .find(|line| line.status == "in_progress")
        .or_else(|| compose.plan.iter().find(|line| line.status != "completed"))
        .map(|line| line.active.clone().unwrap_or_else(|| line.label.clone()))
        .unwrap_or_default();
    let open = compose.plan_open;
    let face = row![
        ui::t(look, Role::Label, format!("{done} of {total}")),
        container(ui::bar(
            look,
            Some(done as f32 / total as f32),
            ui::BarSize::Sm,
            ui::Level::Normal,
            false
        ))
        .width(Length::Fixed(PLAN_METER)),
        container(ui::fit_line(look, Role::Secondary, Ink::Text2, now)).width(Length::Fill),
        ui::icon(
            if open {
                icons::CHEVRON_UP
            } else {
                icons::CHEVRON_DOWN
            },
            look.p.text3
        ),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    let bar = ui::press_row(
        look,
        container(face).padding(ui::tokens::SP2),
        false,
        Msg::Compose(ComposeMsg::TogglePlan),
    );
    if !open {
        return Some(bar);
    }
    let mut list = Column::new().spacing(ui::tokens::SP1);
    for line in &compose.plan {
        let (mark, ink) = match line.status.as_str() {
            "completed" => ("Done", Ink::Text3),
            "in_progress" => ("In progress", Ink::Text),
            _ => ("To do", Ink::Text2),
        };
        list = list.push(
            row![
                container(ui::tc(look, Role::Caption, Ink::Text3, mark))
                    .width(Length::Fixed(PLAN_METER)),
                ui::tc(look, Role::Secondary, ink, ui::isolate(&line.label)),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    let list = container(ui::scroll_fit(look, list, PLAN_HEIGHT)).padding(ui::tokens::SP2);
    Some(column![bar, list].into())
}

/// The cards under the thread, the most urgent one first.
pub(super) fn cards<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP2);
    let compose = &app.chat.compose;
    let screen = &compose.screen;
    let session = app.chat.active_session();
    let name = app.chat.active_kind().map_or("The agent", |k| k.label());
    for (of, line) in &compose.quiet {
        if Some(*of) == session {
            body = body.push(ui::tc(look, Role::Caption, Ink::Text3, line.clone()));
        }
    }
    if let Some(session) = session {
        if screen.approval {
            body = body.push(to_terminal(
                look,
                format!("{name} is asking for approval. Answer it in the terminal."),
            ));
        } else if let Some(ask) = &screen.ask {
            body = body.push(question(app, look, session, ask));
        } else if screen.menu {
            body = body.push(to_terminal(
                look,
                format!("{name} is showing a menu. Answer it in the terminal, then come back."),
            ));
        }
        if let Some(limit) = screen.limit {
            body = body.push(limit_card(app, look, session, name, limit));
        }
        for item in compose.pending.iter().filter(|p| p.session == session) {
            body = body.push(pending(look, item));
        }
    }
    body.into()
}

fn to_terminal(look: &Look, sentence: String) -> Element<'static, Msg> {
    let action = ui::btn(look, ui::Kind::Default, "Show terminal")
        .size(ui::Size::Sm)
        .on_press(Msg::Dock(DockMsg::ShowTerminal));
    ui::callout(look, ui::Severity::Warning, sentence, Some(action.into()))
}

fn question<'a>(app: &'a App, look: &Look, session: SessionId, ask: &'a Ask) -> Element<'a, Msg> {
    let screen = &app.chat.compose.screen;
    let sent = screen.answered.as_deref() == Some(ask.key.as_str());
    let mut choices = Column::new().spacing(ui::tokens::SP_H);
    for option in &ask.prompt.options {
        let mut words = column![ui::t(look, Role::Label, ui::isolate(&option.label))];
        if !option.description.is_empty() {
            words = words.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                ui::isolate(&option.description),
            ));
        }
        let face = row![
            container(ui::tc(
                look,
                Role::MonoSm,
                Ink::Text3,
                option.number.to_string()
            ))
            .width(Length::Fixed(ui::tokens::SP5)),
            words.width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2);
        let face = container(face).padding(ui::tokens::SP1);
        choices = choices.push(if sent {
            Element::from(face)
        } else {
            ui::press_row(
                look,
                face,
                false,
                Msg::Dock(DockMsg::Answer(session, ask.key.clone(), option.number)),
            )
        });
    }
    let mut body = column![
        ui::t(look, Role::CardTitle, ui::isolate(&ask.prompt.question)),
        ui::scroll_fit(look, choices, ASK_HEIGHT),
    ]
    .spacing(ui::tokens::SP2);
    if ask.prompt.other_number.is_some() && !sent {
        body = body.push(other_row(app, look, session, ask));
    }
    let mut footer = Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if sent {
        footer = footer.push(ui::tc(look, Role::Secondary, Ink::Text3, "Answer sent."));
    }
    footer = footer.push(Space::new().width(Length::Fill)).push(
        ui::btn(look, ui::Kind::Ghost, "Or answer in the terminal")
            .size(ui::Size::Sm)
            .on_press(Msg::Dock(DockMsg::ShowTerminal)),
    );
    ui::card(look, body.push(footer)).width(Length::Fill).into()
}

fn other_row<'a>(app: &'a App, look: &Look, session: SessionId, ask: &'a Ask) -> Element<'a, Msg> {
    let words = &app.chat.compose.screen.other;
    let send = Msg::Dock(DockMsg::SendOther(session, ask.key.clone()));
    row![
        ui::field(look, "Type your own answer", words.clone())
            .on_input(|text| Msg::Dock(DockMsg::Other(text)))
            .on_submit(send.clone()),
        ui::btn(look, ui::Kind::Primary, "Send")
            .on_press_maybe((!words.trim().is_empty()).then_some(send)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn clock(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

fn reset_line(resets_at: Option<i64>, now: i64, stopped: bool) -> String {
    let tail = if stopped {
        " Your message above was not sent."
    } else {
        ""
    };
    match resets_at {
        None => format!("The reset time was not reported.{tail}"),
        Some(at) => {
            let minutes = ((at - now) / 60_000).max(1);
            let wait = if minutes >= 60 {
                format!("{} h {} min", minutes / 60, minutes % 60)
            } else {
                format!("{minutes} min")
            };
            format!("It resets at {}, in {wait}.{tail}", clock(at))
        }
    }
}

fn limit_card<'a>(
    app: &'a App,
    look: &Look,
    session: SessionId,
    name: &str,
    limit: Limit,
) -> Element<'a, Msg> {
    let compose = &app.chat.compose;
    let scheduled = compose
        .pending
        .iter()
        .any(|p| p.session == session && p.send_at.is_some());
    let stopped = app.chat.stopped_message().is_some();
    let now = chrono::Utc::now().timestamp_millis();
    let mut actions = Row::new().spacing(ui::tokens::SP2);
    let mut first = true;
    for pane in app.panes.iter().filter(|pane| {
        pane.kind.agent().is_some() && !pane.ended() && pane.snapshot.session != session
    }) {
        let kind = if first {
            ui::Kind::Primary
        } else {
            ui::Kind::Default
        };
        first = false;
        actions = actions.push(
            ui::btn(look, kind, format!("Continue in {}", pane.kind.label()))
                .size(ui::Size::Sm)
                .on_press(Msg::ChatSwitch(pane.snapshot.session)),
        );
    }
    if let Some(at) = limit.resets_at {
        if stopped && !scheduled {
            actions = actions.push(
                ui::btn(look, ui::Kind::Default, format!("Send at {}", clock(at)))
                    .size(ui::Size::Sm)
                    .on_press(Msg::Dock(DockMsg::SendAtReset(at))),
            );
        }
        let reminded = compose.screen.reminder == Some(at);
        let label = if reminded {
            "Reminder set".to_string()
        } else {
            format!("Notify me at {}", clock(at))
        };
        actions = actions.push(
            ui::btn(look, ui::Kind::Default, label)
                .size(ui::Size::Sm)
                .on_press_maybe((!reminded).then_some(Msg::Dock(DockMsg::NotifyAtReset(at)))),
        );
    }
    let body = column![
        ui::t(
            look,
            Role::CardTitle,
            format!("{name}'s usage limit is reached.")
        ),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            reset_line(limit.resets_at, now, stopped && !scheduled)
        ),
        actions.wrap(),
    ]
    .spacing(ui::tokens::SP2);
    ui::card(look, body).width(Length::Fill).into()
}

fn pending(look: &Look, item: &Pending) -> Element<'static, Msg> {
    let state = item
        .send_at
        .map_or("Queued".to_string(), |at| format!("Sends at {}", clock(at)));
    row![
        container(ui::fit_line(
            look,
            Role::Body,
            Ink::Text2,
            ui::isolate(&item.text)
        ))
        .width(Length::Fill),
        ui::tc(look, Role::Caption, Ink::Text3, state),
        ui::btn(look, ui::Kind::Ghost, "Edit")
            .size(ui::Size::Sm)
            .on_press(Msg::Compose(ComposeMsg::EditPending(item.id))),
        ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Cancel",
            IconSize::Sm,
            false,
            Some(Msg::Compose(ComposeMsg::CancelPending(item.id)))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}
