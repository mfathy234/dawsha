//! One session's detail in the Mini window: what it is doing, what it asks, the last exchange, its to-do list,
//! the end of its terminal and the reply box.

use crate::app::{mini_send_blocked, App, MiniMsg, Msg, SENT_FOR};
use crate::mini::{self, Pill};
use crate::pane::Pane;
use crate::ui::{self, icons, BarSize, Ink, Kind, Level, Look, Role, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, mouse_area, row, Column};
use iced::{Element, Length};

use super::home_marks::agent_mark;

const TAIL_LINES: usize = 3;

fn well<'a>(look: &Look, content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    ui::well_card(look, content, ui::tokens::R_CONTROL)
        .padding(ui::tokens::SP2)
        .into()
}

/// The project a pane runs in, by the name the person gave it.
pub(super) fn project_of(app: &App, pane: &Pane) -> String {
    let Some(folder) = pane.launch.as_ref().map(|launch| launch.cwd.as_str()) else {
        return String::new();
    };
    app.settings
        .project_names
        .iter()
        .find(|(known, _)| crate::recent::same(known, folder))
        .map_or_else(|| crate::recent::label(folder), |(_, name)| name.clone())
}

fn screen_tail(pane: &Pane, rows: usize) -> String {
    let lines = &pane.snapshot.lines;
    let kept = lines
        .iter()
        .map(|line| line.trim_end())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    kept[kept.len().saturating_sub(rows)..].join("\n")
}

fn now_line(app: &App, pane: &Pane, pill: Pill, question: &str) -> String {
    let step = app
        .todo_feed
        .get(&pane.snapshot.session)
        .map(|todo| todo.current.clone())
        .filter(|step| !step.is_empty());
    match pill {
        Pill::NeedsYou if question.is_empty() => "Waiting for you".to_string(),
        Pill::NeedsYou => format!("Waiting for you: {question}"),
        Pill::Working => step.unwrap_or_else(|| "Thinking".to_string()),
        Pill::Idle => "Idle".to_string(),
        Pill::Ended => "Exited".to_string(),
    }
}

/// The relay chat's chip and one button for each other agent it can be handed to.
fn relay_row(app: &App, look: &Look, pane: &Pane) -> Option<Element<'static, Msg>> {
    let session = pane.snapshot.session;
    if app.chat.active_session() != Some(session) || app.chat.stretches.len() < 2 {
        return None;
    }
    let mut kinds = vec![pane.kind];
    let mut line = row![ui::chip(
        look,
        Tone::Accent,
        format!("Relay · {}", pane.kind.label())
    )]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    for other in &app.panes {
        if other.kind.agent().is_none() || other.ended() || kinds.contains(&other.kind) {
            continue;
        }
        kinds.push(other.kind);
        line = line.push(
            ui::btn(
                look,
                Kind::Ghost,
                format!("Switch to {}", other.kind.label()),
            )
            .size(ui::Size::Sm)
            .on_press(Msg::MiniSwitchAgent(other.snapshot.session)),
        );
    }
    Some(line.into())
}

fn answer_buttons(
    look: &Look,
    session: SessionId,
    pane: usize,
    prompt: String,
) -> Element<'static, Msg> {
    let answer = |allow: bool, prompt: String| {
        Msg::NotifyActivated(crate::notify_toast::Activation {
            session: session.0,
            answer: Some(allow),
            prompt: Some(prompt),
        })
    };
    row![
        ui::btn(look, Kind::Primary, "Allow")
            .consent((session.0, prompt.as_str()))
            .size(ui::Size::Sm)
            .on_press(answer(true, prompt.clone())),
        ui::btn(look, Kind::Default, "Deny")
            .size(ui::Size::Sm)
            .on_press(answer(false, prompt)),
        ui::btn(look, Kind::Ghost, "Open in Dawsha")
            .size(ui::Size::Sm)
            .on_press(Msg::MiniFocus(pane)),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

pub(super) fn detail(app: &App, look: &Look, session: SessionId) -> Element<'static, Msg> {
    let Some((index, pane)) = app
        .panes
        .iter()
        .enumerate()
        .find(|(_, pane)| pane.snapshot.session == session)
    else {
        return ui::empty_line(look, "That session is no longer open.");
    };
    let pill = mini::pill_for(pane);
    let question = crate::inbox_page::question(&screen_tail(pane, crate::pane::STATUS_TAIL_ROWS));
    let prompt = mini::permission_prompt(pane);
    // The question is written in full below unless a permission preview takes its place.
    let asked = if pill == Pill::NeedsYou && prompt.is_some() {
        question.text.clone()
    } else {
        String::new()
    };
    let project = project_of(app, pane);
    let mut name = column![ui::fill_line(
        look,
        Role::CardTitle,
        Ink::Text,
        pane.name.clone()
    )]
    .width(Length::Fill);
    if !project.is_empty() {
        name = name.push(ui::fill_line(look, Role::Secondary, Ink::Text3, project));
    }
    let title = row![agent_mark(look, pane.kind, app.settings.theme), name]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    let mut body: Column<'static, Msg> = column![title].spacing(ui::tokens::SP3);
    if let Some(relay) = relay_row(app, look, pane) {
        body = body.push(relay);
    }
    body = body.push(ui::tc(
        look,
        Role::Secondary,
        if pill == Pill::NeedsYou {
            Ink::Needs
        } else {
            Ink::Text2
        },
        now_line(app, pane, pill, &asked),
    ));
    if let Some(prompt) = prompt {
        body = body.push(well(
            look,
            ui::mono_block::<Msg>(look, Ink::Text2, screen_tail(pane, 6)),
        ));
        body = body.push(answer_buttons(look, session, index, prompt));
    } else if pill == Pill::NeedsYou {
        let mut waiting = column![ui::tc(
            look,
            Role::Body,
            Ink::Text,
            if question.text.is_empty() {
                "The agent is waiting for you. Open the session to see what it needs.".to_string()
            } else {
                question.text.clone()
            }
        )]
        .spacing(ui::tokens::SP1);
        for reply in &question.replies {
            waiting = waiting.push(ui::tc(look, Role::Secondary, Ink::Text2, reply.label()));
        }
        body = body.push(waiting).push(
            ui::btn(look, Kind::Default, "Open in Dawsha")
                .size(ui::Size::Sm)
                .on_press(Msg::MiniFocus(index)),
        );
    }
    let exchange = app
        .mini
        .exchange
        .as_ref()
        .filter(|(of, _)| *of == session)
        .map(|(_, exchange)| exchange);
    if let Some(exchange) = exchange {
        if !exchange.asked.is_empty() {
            body = body.push(well(
                look,
                ui::tc(look, Role::Secondary, Ink::Text, exchange.asked.clone()),
            ));
        }
        if !exchange.reply.is_empty() {
            body = body.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                exchange.reply.join("\n"),
            ));
        }
        if exchange.files > 0 {
            body = body.push(
                row![
                    ui::fill_line(
                        look,
                        Role::Secondary,
                        Ink::Text2,
                        format!(
                            "{} +{} -{}",
                            crate::home_summary::many(exchange.files, "file"),
                            exchange.added,
                            exchange.removed
                        )
                    ),
                    ui::btn(look, Kind::Default, "Review")
                        .size(ui::Size::Sm)
                        .on_press(Msg::MiniReview(session)),
                ]
                .spacing(ui::tokens::SP2)
                .align_y(iced::Alignment::Center),
            );
        }
    }
    if let Some(plan) = app.todo_plans.get(&session).filter(|plan| !plan.is_empty()) {
        let done = plan
            .iter()
            .filter(|step| step.status == "completed")
            .count();
        let mut list = column![
            ui::tc(
                look,
                Role::Caption,
                Ink::Text3,
                format!("To-do {done} of {}", plan.len())
            ),
            ui::bar(
                look,
                Some(done as f32 / plan.len() as f32),
                BarSize::Sm,
                Level::Normal,
                false
            ),
        ]
        .spacing(ui::tokens::SP1);
        for step in plan {
            let (mark, ink, label) = match step.status.as_str() {
                "completed" => (
                    ui::icon_ink(look, icons::CIRCLE_CHECK, ui::tokens::ICON_MD, Ink::Accent),
                    Ink::Text3,
                    step.label.clone(),
                ),
                "in_progress" => (
                    ui::spinner::spinner(look),
                    Ink::Text,
                    step.active.clone().unwrap_or_else(|| step.label.clone()),
                ),
                _ => (
                    ui::icon_ink(look, icons::CIRCLE, ui::tokens::ICON_MD, Ink::Text3),
                    Ink::Text2,
                    step.label.clone(),
                ),
            };
            list = list.push(
                row![
                    mark,
                    ui::tc(look, Role::Secondary, ink, label).width(Length::Fill)
                ]
                .spacing(ui::tokens::SP2)
                .align_y(iced::Alignment::Center),
            );
        }
        body = body.push(list);
    }
    let tail = screen_tail(pane, TAIL_LINES);
    let last = tail.lines().last().unwrap_or("").trim().to_string();
    let head = mouse_area(
        row![
            ui::icon_sized(
                if app.mini.terminal_open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_UP
                },
                14.0,
                look.p.text3
            ),
            ui::tc(look, Role::Caption, Ink::Text3, "Terminal"),
            ui::fill_line(
                look,
                Role::MonoSm,
                Ink::Text3,
                if app.mini.terminal_open {
                    String::new()
                } else {
                    last
                }
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
    )
    .on_press(Msg::Mini(MiniMsg::ToggleTerminal))
    .interaction(iced::mouse::Interaction::Pointer);
    body = body.push(ui::focus::stop(head).press(|| vec![Msg::Mini(MiniMsg::ToggleTerminal)]));
    if app.mini.terminal_open {
        let output = if tail.is_empty() {
            "No output yet".to_string()
        } else {
            tail
        };
        body = body.push(well(look, ui::mono_block::<Msg>(look, Ink::Text2, output)));
    }
    if let Some(usage) = usage_line(app, pane) {
        body = body.push(ui::tc(look, Role::Caption, Ink::Text3, usage));
    }
    container(body).width(Length::Fill).into()
}

fn usage_line(app: &App, pane: &Pane) -> Option<String> {
    let info = app.live.statuses.get(pane.agent_session.as_deref()?)?;
    let mut parts = Vec::new();
    if let Some(context) = info.context_percent {
        parts.push(format!("Context {context:.0}%"));
    }
    if let Some(cost) = info.cost_usd.filter(|cost| *cost > 0.0) {
        parts.push(if cost < 0.01 {
            "under $0.01".to_string()
        } else {
            format!("${cost:.2}")
        });
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The reply box under the detail; its draft stays with the session.
pub(super) fn composer(app: &App, look: &Look, session: SessionId) -> Element<'static, Msg> {
    let blocked = mini_send_blocked(app, session);
    let draft = app.mini.draft().to_string();
    let ready = blocked.is_none() && !draft.trim().is_empty();
    let mut input = ui::field(look, "Message this session", draft);
    if blocked.is_none() {
        input = input.on_input(Msg::MiniDraft).on_submit(Msg::MiniSend);
    }
    let line = row![
        input,
        ui::btn(look, Kind::Primary, "Send").on_press_maybe(ready.then_some(Msg::MiniSend)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let sent = app
        .mini
        .sent
        .is_some_and(|(of, at)| of == session && at.elapsed() < SENT_FOR);
    let held = app.mini.held == Some(session);
    let note = if sent {
        Some("Sent")
    } else if held {
        Some("Not sent: the session asked something. Your text is in its prompt.")
    } else {
        blocked
    };
    let mut block = column![line].spacing(ui::tokens::SP1);
    if let Some(note) = note {
        block = block.push(ui::tc(look, Role::Caption, Ink::Text3, note));
    }
    block.into()
}
