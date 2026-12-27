//! One session's detail in the Mini window: what it is doing, what it asks, the last exchange, its to-do list,
//! the end of its terminal and the reply box.

use crate::app::{mini_send_blocked, App, MiniMsg, Msg, SENT_FOR};
use crate::mini::{self, Pill};
use crate::pane::Pane;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, mouse_area, row, Column};
use iced::{Element, Length};

use super::mini_rows::{answers, changes_words, review, session_mark};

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

pub(super) fn screen_tail(pane: &Pane, rows: usize) -> String {
    let lines = pane.live_lines();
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

/// A small heading over the words it names.
fn said(look: &Look, label: &'static str, words: String) -> Element<'static, Msg> {
    column![
        ui::tc(look, Role::Secondary, Ink::Text2, label),
        ui::tc(look, Role::Body, Ink::Text, words),
    ]
    .spacing(ui::tokens::SP_H)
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
        Role::SectionTitle,
        Ink::Text,
        app.shown_name(pane).into_owned()
    )]
    .width(Length::Fill);
    if !project.is_empty() {
        name = name.push(ui::fill_line(look, Role::Secondary, Ink::Text2, project));
    }
    let title = row![
        session_mark(look, pane.kind, app.settings.theme, 40.0),
        name
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    let mut body: Column<'static, Msg> =
        column![column![title, ui::seam(look)].spacing(ui::tokens::SP3)].spacing(ui::tokens::SP3);
    let mut now = row![]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if pill == Pill::Working {
        now = now.push(ui::spinner::working(look));
    }
    let ink = match pill {
        Pill::NeedsYou => Ink::Needs,
        Pill::Working => Ink::Text,
        Pill::Idle | Pill::Ended => Ink::Text2,
    };
    body = body.push(now.push(
        ui::tc(look, Role::Body, ink, now_line(app, pane, pill, &asked)).width(Length::Fill),
    ));
    if let Some(prompt) = prompt {
        body = body.push(well(
            look,
            ui::mono_block::<Msg>(
                look,
                Ink::Text2,
                super::mini_rows::asked_command(pane, &prompt),
            ),
        ));
        body = body.push(
            answers(look, session.0, prompt).push(
                ui::btn(look, Kind::Ghost, "Open in Dawsha")
                    .size(ui::Size::Xs)
                    .on_press(Msg::MiniFocus(index)),
            ),
        );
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
            body = body.push(said(look, "You asked", exchange.asked.clone()));
        }
        if !exchange.reply.is_empty() {
            body = body.push(said(look, "Last reply", exchange.reply.join("\n")));
        }
        if exchange.files > 0 {
            let words = changes_words(exchange.files, exchange.added, exchange.removed);
            body = body.push(
                row![
                    ui::fill_line(look, Role::Body, Ink::Text, words),
                    review(look, session.0),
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
        let head = column![
            row![
                ui::line(
                    look,
                    Role::Secondary,
                    Ink::Accent,
                    format!("{done}/{}", plan.len())
                )
                .font(ui::fonts::ui_semi()),
                ui::line(look, Role::Secondary, Ink::Text2, "Plan"),
            ]
            .spacing(ui::tokens::SP1),
            ui::bar::thin(look, done as f32 / plan.len() as f32),
        ]
        .spacing(6);
        let mut list = column![].spacing(ui::tokens::SP_H);
        let folded = crate::panel::folded_steps(plan.iter().map(|step| step.status.as_str()));
        let state = crate::app::todo_feed::state_of_session(app, session);
        for step in plan
            .iter()
            .filter(|step| folded == 0 || step.status != "completed")
        {
            let (mark, ink, label) = match crate::todo_truth::mark(&step.status, state) {
                crate::todo_truth::Mark::Done => (
                    ui::icon_ink(look, icons::CIRCLE_CHECK, ui::tokens::ICON_SM, Ink::Accent),
                    Ink::Text3,
                    step.label.clone(),
                ),
                crate::todo_truth::Mark::Turning => (
                    ui::spinner::working(look),
                    Ink::Text,
                    step.active.clone().unwrap_or_else(|| step.label.clone()),
                ),
                crate::todo_truth::Mark::Paused => (
                    ui::icon_ink(look, icons::CIRCLE_HALF, ui::tokens::ICON_SM, Ink::Text2),
                    Ink::Text,
                    step.label.clone(),
                ),
                crate::todo_truth::Mark::Open => (
                    ui::icon_ink(look, icons::CIRCLE, ui::tokens::ICON_SM, Ink::Text3),
                    Ink::Text2,
                    step.label.clone(),
                ),
            };
            list = list.push(
                row![
                    mark,
                    ui::tc(look, Role::Body, ink, label).width(Length::Fill)
                ]
                .spacing(ui::tokens::SP2)
                .padding([1.0, 0.0])
                .align_y(iced::Alignment::Center),
            );
        }
        body = body.push(column![head, list].spacing(ui::tokens::SP2));
    }
    if let Some(usage) = usage_line(app, pane) {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text3, usage));
    }
    let tail = screen_tail(pane, TAIL_LINES);
    let last = tail.lines().last().unwrap_or("").trim().to_string();
    body = body.push(terminal_line(look, last, app.mini.terminal_open));
    if app.mini.terminal_open {
        let output = if tail.is_empty() {
            "No output yet".to_string()
        } else {
            tail
        };
        body = body.push(well(look, ui::mono_block::<Msg>(look, Ink::Text2, output)));
    }
    container(body).width(Length::Fill).into()
}

/// The folded terminal: its last line, and a press that shows the few before it.
fn terminal_line(look: &Look, last: String, open: bool) -> Element<'static, Msg> {
    let drawn = *look;
    let shown = if open { String::new() } else { last };
    let tail = iced::widget::responsive(move |size| {
        let words = ui::fit_width(&shown, size.width, Role::MonoSm, None);
        container(ui::line(&drawn, Role::MonoSm, Ink::Text3, words))
            .align_right(Length::Fill)
            .into()
    })
    .height(Length::Fixed(Role::MonoSm.metrics().1));
    let line = row![
        ui::icon_sized(icons::TERMINAL, ui::tokens::ICON_SM, look.p.text2),
        ui::line(look, Role::Secondary, Ink::Text2, "Terminal"),
        tail,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let head = mouse_area(
        ui::well_card(look, line, ui::tokens::R_CONTROL).padding([ui::tokens::SP2, 10.0]),
    )
    .on_press(Msg::Mini(MiniMsg::ToggleTerminal))
    .interaction(iced::mouse::Interaction::Pointer);
    ui::focus::stop(head)
        .press(|| vec![Msg::Mini(MiniMsg::ToggleTerminal)])
        .into()
}

/// The send button: the accent while there is something to send.
fn send_button(look: &Look, ready: bool) -> Element<'static, Msg> {
    let (fill, ink) = if ready {
        (look.p.accent, look.p.on_accent)
    } else {
        (look.fill_neutral, look.p.text3)
    };
    let face = container(ui::icon_sized(icons::ARROW_UP, ui::tokens::ICON_MD, ink))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let button = ui::press::press(face)
        .width(Length::Fixed(ui::tokens::H_LG))
        .height(Length::Fixed(ui::tokens::H_LG))
        .padding(0)
        .key("mini-send")
        .on_press_maybe(ready.then_some(Msg::MiniSend))
        .filled(Some(fill), fill, ink, ui::tokens::R_CONTROL);
    ui::tip_on(look, button, "Send")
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
    let shell = |pane: &&crate::pane::Pane| pane.kind.agent().is_none();
    let of = app.panes.iter().find(|p| p.snapshot.session == session);
    if of.filter(shell).is_some() {
        // A shell takes no message, so there is no box that cannot be used.
        return iced::widget::Space::new().into();
    }
    let blocked = mini_send_blocked(app, session);
    let draft = app.mini.draft().to_string();
    let ready = blocked.is_none() && !draft.trim().is_empty();
    let mut input = ui::field(look, "Message this session", draft);
    if blocked.is_none() {
        input = input.on_input(Msg::MiniDraft).on_submit(Msg::MiniSend);
    }
    let line = row![input, send_button(look, ready),]
        .spacing(6)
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
