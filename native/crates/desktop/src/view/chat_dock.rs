//! What stands between the thread and the box: the plan above it, and a question, a menu, an approval, a usage limit or a
//! kept message under it.

use crate::app::{App, CarryOnMsg, ComposeMsg, DockMsg, Msg, SwitchMsg};
use crate::chat_compose::{Limit, Pending};
use crate::model_list::{full_name, maker_name, same_model, short_name, Stage};
use crate::todo_truth::Mark;
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use dawsha_core::ids::SessionId;
use dawsha_models::Maker;
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column, Row};
use iced::{Element, Length};

const PLAN_METER: f32 = 80.0;
const PLAN_HEIGHT: f32 = 180.0;

/// The agent's checklist as one line; it hides when it is empty or all done.
pub(super) fn plan(app: &App, look: &Look, thin: bool) -> Option<Element<'static, Msg>> {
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
    let mut face = row![ui::t(look, Role::Label, format!("{done} of {total}"))]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center);
    if !thin {
        let share = Some(done as f32 / total as f32);
        let meter = ui::bar(look, share, ui::BarSize::Sm, ui::Level::Normal, false);
        face = face.push(container(meter).width(Length::Fixed(PLAN_METER)));
    }
    let face = face
        .push(container(ui::fit_line(look, Role::Secondary, Ink::Text2, now)).width(Length::Fill))
        .push(ui::icon(
            if open {
                icons::CHEVRON_UP
            } else {
                icons::CHEVRON_DOWN
            },
            look.p.text3,
        ));
    let pad = if thin {
        ui::tokens::SP1
    } else {
        ui::tokens::SP2
    };
    let bar = ui::press_row(
        look,
        container(face).padding(pad),
        false,
        Msg::Compose(ComposeMsg::TogglePlan),
    );
    if !open {
        return Some(bar);
    }
    let mut list = Column::new().spacing(ui::tokens::SP1);
    let state = app
        .chat
        .active_session()
        .and_then(|session| crate::app::todo_feed::state_of_session(app, session));
    for line in &compose.plan {
        let (mark, ink) = match crate::todo_truth::mark(&line.status, state) {
            Mark::Done => ("Done", Ink::Text3),
            Mark::Turning => ("In progress", Ink::Text),
            Mark::Paused => ("Paused", Ink::Text),
            Mark::Open => ("To do", Ink::Text2),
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
    let Some(session) = session else {
        return body.into();
    };
    let starting = app
        .panes
        .iter()
        .any(|p| p.snapshot.session == session && crate::app::chat::starting(p));
    if starting {
        let words = format!("Starting {name}… Your message is sent when it is ready.");
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text2, words));
    }
    if let Some(line) = switching_card(app, look) {
        body = body.push(line);
    }
    if let Some(permission) = &screen.permission {
        body = body.push(super::chat_permission::card(
            look, session, name, permission,
        ));
    } else if screen.approval {
        body = body.push(to_terminal(
            look,
            format!("{name} is asking for approval. Answer it in the terminal."),
        ));
    } else if let Some(ask) = &screen.ask {
        body = body.push(super::chat_ask::card(app, look, session, ask));
    } else if screen.menu {
        body = body.push(to_terminal(
            look,
            format!("{name} is showing a menu. Answer it in the terminal, then come back."),
        ));
    }
    let now = chrono::Utc::now().timestamp_millis();
    let logged = || {
        let turns = &app.chat.stretches.last()?.turns;
        crate::chat_log::limit_in(turns, now)
    };
    let waited = app.carry_on.limits.waiting_until(session).map(|at| Limit {
        resets_at: Some(at),
    });
    if let Some(limit) = waited.or(screen.limit).or_else(logged) {
        body = body.push(limit_card(app, look, session, limit));
    }
    let held = if starting {
        "Waiting to start"
    } else {
        "Queued"
    };
    for item in compose.pending.iter().filter(|p| p.session == session) {
        body = body.push(pending(look, item, held));
    }
    body.into()
}

/// Where the message waiting for another model stands, with the way to call it off.
fn switching_card(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let next = app.chat.next.as_ref();
    let active = app.chat.active_session()?;
    let wanted = next
        .map(|n| n.to.clone())
        .or_else(|| app.chat.choice.clone())?;
    let has = crate::app::current_model(app, active);
    let other = !same_model(&wanted.model, &has.model);
    let target = short_name(&wanted.model);
    let cancel = ui::btn(look, ui::Kind::Ghost, "Cancel")
        .size(ui::Size::Sm)
        .on_press(Msg::Switch(SwitchMsg::Cancel));
    let waits = next.is_none_or(|n| n.stage == Stage::Waiting);
    if waits {
        let working = app.chat.compose.screen.working;
        if next.is_none() && (!working || !other) {
            return None;
        }
        let from = short_name(&has.model);
        if !working {
            let words = format!("{target} is next. What is queued for {from} goes first.");
            return Some(ui::callout(
                look,
                ui::Severity::Info,
                words,
                Some(cancel.into()),
            ));
        }
        let stop = ui::btn(look, ui::Kind::Default, format!("Stop {from}, start now"))
            .size(ui::Size::Sm)
            .on_press(Msg::Switch(SwitchMsg::StopAndStart));
        let body = column![
            ui::t(look, Role::CardTitle, format!("{target} is next")),
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                format!("It starts when {from} finishes, so two agents never edit the same files.")
            ),
            row![stop, cancel].spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP2);
        return Some(ui::card(look, body).width(Length::Fill).into());
    }
    if next?.stage == Stage::Loading {
        let words = format!("Loading {target}…");
        return Some(ui::callout(
            look,
            ui::Severity::Info,
            words,
            Some(cancel.into()),
        ));
    }
    let asking = matches!(next?.stage, Stage::Starting { session: Some(joining), .. }
    if joining != active && app.panes.iter().any(|pane| {
        pane.snapshot.session == joining
            && pane.activity == Some(dawsha_status::rules::RuleState::Blocked)
    }));
    let (words, actions) = if asking {
        let show = ui::btn(look, ui::Kind::Default, "Show its terminal")
            .size(ui::Size::Sm)
            .on_press(Msg::Switch(SwitchMsg::ShowJoining));
        (
            format!("{target} is asking something before it can start."),
            row![show, cancel].spacing(ui::tokens::SP2),
        )
    } else {
        (
            format!("Starting {target}… Your message is sent when it is ready."),
            row![cancel],
        )
    };
    Some(ui::callout(
        look,
        ui::Severity::Info,
        words,
        Some(actions.into()),
    ))
}

fn to_terminal(look: &Look, sentence: String) -> Element<'static, Msg> {
    let action = ui::btn(look, ui::Kind::Default, "Show terminal")
        .size(ui::Size::Sm)
        .on_press(Msg::Dock(DockMsg::ShowTerminal));
    ui::callout(look, ui::Severity::Warning, sentence, Some(action.into()))
}

/// The time, with its day when that is not today: weekly limits reset days later.
pub(super) fn clock(at_ms: i64) -> String {
    let Some(at) = chrono::DateTime::from_timestamp_millis(at_ms) else {
        return String::new();
    };
    let at = at.with_timezone(&chrono::Local);
    let days = (at.date_naive() - chrono::Local::now().date_naive()).num_days();
    let form = match days {
        0 => "%H:%M",
        1..=6 => "%H:%M on %A",
        _ => "%H:%M on %b %-d",
    };
    at.format(form).to_string()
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
            let wait = if minutes >= 48 * 60 {
                format!("{} days", minutes / (24 * 60))
            } else if minutes >= 60 {
                format!("{} h {} min", minutes / 60, minutes % 60)
            } else {
                format!("{minutes} min")
            };
            format!("It resets at {}, in {wait}.{tail}", clock(at))
        }
    }
}

fn limit_card<'a>(app: &'a App, look: &Look, session: SessionId, limit: Limit) -> Element<'a, Msg> {
    let compose = &app.chat.compose;
    let scheduled = compose
        .pending
        .iter()
        .any(|p| p.session == session && p.send_at.is_some());
    let stopped = app.chat.stopped_message().is_some();
    let now = chrono::Utc::now().timestamp_millis();
    let mut actions = Row::new().spacing(ui::tokens::SP2);
    let carried = app.carry_on.limits.waiting_until(session);
    if carried.is_some() {
        actions = actions.push(
            ui::btn(look, ui::Kind::Ghost, "Cancel")
                .size(ui::Size::Sm)
                .on_press(Msg::CarryOn(CarryOnMsg::Cancel(session))),
        );
    }
    if let Some(at) = limit.resets_at {
        if stopped && !scheduled {
            actions = actions.push(
                ui::btn(look, ui::Kind::Ghost, format!("Send at {}", clock(at)))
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
            ui::btn(look, ui::Kind::Ghost, label)
                .size(ui::Size::Sm)
                .on_press_maybe((!reminded).then_some(Msg::Dock(DockMsg::NotifyAtReset(at)))),
        );
    }
    let has = crate::app::current_model(app, session).model;
    let title = format!("{} has reached its limit", maker_name(has.maker));
    let mut reset = reset_line(limit.resets_at, now, stopped && !scheduled);
    if let Some(at) = carried {
        reset = format!("{reset} Continues at {}.", clock(at));
    }
    let mut body = column![column![
        ui::t(look, Role::CardTitle, title),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            format!("{reset} Continue in this chat with:")
        ),
    ]
    .spacing(ui::tokens::SP1),]
    .spacing(ui::tokens::SP2);
    let mut offered: Vec<Maker> = Vec::new();
    for model in app.models.now().models {
        let maker = model.maker;
        if maker == has.maker
            || offered.contains(&maker)
            || !super::chat_picker::has_room(app, maker)
        {
            continue;
        }
        offered.push(maker);
        let left = match maker {
            Maker::Local => Some("Free".to_string()),
            _ => super::chat_picker::left_words(app, maker),
        };
        let mut face = row![
            super::chat_picker::mark(app, look, maker),
            container(ui::t(look, Role::Label, full_name(&model))).width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
        if let Some(left) = left {
            face = face.push(ui::tc(look, Role::Caption, Ink::Text3, left));
        }
        body = body.push(ui::press_row(
            look,
            face,
            false,
            Msg::Switch(SwitchMsg::Continue(model)),
        ));
    }
    body = body.push(actions.wrap());
    ui::card(look, body).width(Length::Fill).into()
}

fn pending(look: &Look, item: &Pending, held: &str) -> Element<'static, Msg> {
    let state = item
        .send_at
        .map_or(held.to_string(), |at| format!("Sends at {}", clock(at)));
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
