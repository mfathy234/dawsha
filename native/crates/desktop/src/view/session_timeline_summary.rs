//! The top of the Timeline: how long and how much, the time in each state and the insights.

use super::send;
use crate::app::session_timeline::TimelineMsg;
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::timeline_insights::{segments, spent};
use crate::ui::bar::{split_bar, Part};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Size};
use dawsha_timeline::timeline::{format_span, TimelineKind};
use iced::widget::{column, row, Column, Row, Space};
use iced::{Alignment, Element, Length};

fn now_ms() -> i64 {
    crate::services::now_millis()
}

fn changes<'a>(app: &'a App) -> &'a [(i64, State)] {
    app.panes
        .get(app.focused)
        .and_then(|pane| app.panel.timeline.states.get(&pane.snapshot.session.0))
        .map_or(&[], Vec::as_slice)
}

/// The end of the stretch being shown: now for a running session, else its last event.
fn end(app: &App) -> i64 {
    let live =
        app.panel.timeline.past.is_none() && app.panes.get(app.focused).is_some_and(|p| !p.ended());
    let last = app.panel.timeline.events.iter().map(|e| e.at).max();
    if live {
        now_ms()
    } else {
        last.unwrap_or_else(now_ms)
    }
}

fn cost(app: &App) -> Option<f64> {
    if app.panel.timeline.past.is_some() {
        return None;
    }
    let pane = app.panes.get(app.focused)?;
    app.live
        .statuses
        .get(pane.agent_session.as_deref()?)?
        .cost_usd
}

pub(super) fn head<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let events = &app.panel.timeline.events;
    let mut parts = Vec::new();
    if let Some(first) = events.iter().map(|e| e.at).min() {
        parts.push(format_span((end(app) - first).max(0)));
    }
    let prompts = events
        .iter()
        .filter(|e| e.is_kind(TimelineKind::Prompt))
        .count();
    let plural = if prompts == 1 { "" } else { "s" };
    parts.push(format!("{prompts} prompt{plural}"));
    if let Some(cost) = cost(app) {
        parts.push(format!("${cost:.2}"));
    }
    let mut line = row![
        ui::line(look, Role::Secondary, Ink::Text3, parts.join(" · ")),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if app.panel.timeline.past.is_none() {
        line = line.push(
            ui::btn(look, Kind::Primary, "Replay")
                .icon(icons::REPLAY)
                .size(Size::Sm)
                .on_press(send(TimelineMsg::Replay)),
        );
    }
    line.into()
}

/// The bar of the time spent in each state, with its legend.
pub(super) fn bar<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let stretches = segments(changes(app), end(app));
    if stretches.is_empty() {
        return None;
    }
    let color = |state| match state {
        State::Needs => look.p.needs,
        State::Working => look.p.working,
        State::Done => look.p.done,
        State::Exited => look.p.err,
        State::Idle => look.p.text3,
    };
    let units = |ms: i64| usize::try_from(ms / 1000).unwrap_or(0).max(1);
    let parts: Vec<Part> = stretches
        .iter()
        .map(|stretch| Part {
            units: units(stretch.length()),
            color: color(stretch.state),
            striped: false,
        })
        .collect();
    let total = parts.iter().map(|part| part.units).sum();
    let legend = Row::with_children(
        [State::Working, State::Needs, State::Done, State::Idle]
            .into_iter()
            .filter_map(|state| {
                let time = spent(&stretches, state);
                (time > 0).then(|| {
                    row![
                        ui::state_mark(look, state, false),
                        ui::line(
                            look,
                            Role::Caption,
                            Ink::Text3,
                            format!("{} {}", state.label(), format_span(time))
                        ),
                    ]
                    .spacing(ui::tokens::SP1)
                    .align_y(Alignment::Center)
                    .into()
                })
            }),
    )
    .spacing(ui::tokens::SP3)
    .wrap();
    Some(
        column![split_bar(parts, total), legend]
            .spacing(ui::tokens::SP2)
            .into(),
    )
}

fn fact<'a>(look: &Look, label: &'static str, value: String) -> Element<'a, Msg> {
    column![
        ui::line(look, Role::Caption, Ink::Text3, label),
        ui::tc(look, Role::Secondary, Ink::Text, value).width(Length::Fill),
    ]
    .spacing(2)
    .into()
}

pub(super) fn insights<'a>(app: &'a App, look: &Look, folder: &str) -> Option<Element<'a, Msg>> {
    let state = &app.panel.timeline;
    let changes: &[(i64, State)] = if state.past.is_some() {
        &[]
    } else {
        changes(app)
    };
    let found = crate::timeline_insights::insights(&state.events, changes, end(app), folder);
    let mut rows: Vec<Element<'a, Msg>> = Vec::new();
    if let Some((working, needs, done)) = found.time {
        let words = format!(
            "working {} · waiting on you {} · done {}",
            format_span(working),
            format_span(needs),
            format_span(done)
        );
        rows.push(fact(look, "Time", words));
    }
    if let Some((total, longest)) = found.waits {
        let words = format!(
            "{} in total, longest {}",
            format_span(total),
            format_span(longest)
        );
        rows.push(fact(look, "You kept it waiting", words));
    }
    if !found.files.is_empty() {
        let mut list = Column::new().spacing(2).push(ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            "Files touched most",
        ));
        for file in &found.files {
            let plural = if file.edits == 1 { "" } else { "s" };
            list = list.push(
                row![
                    iced::widget::container(ui::fit_line(
                        look,
                        Role::MonoSm,
                        Ink::Text,
                        ui::isolate(&file.path)
                    ))
                    .width(Length::Fill)
                    .clip(true),
                    ui::line(
                        look,
                        Role::Caption,
                        Ink::Text3,
                        format!("{} edit{plural}", file.edits)
                    ),
                ]
                .spacing(ui::tokens::SP2),
            );
        }
        rows.push(list.into());
    }
    if found.commands > 0 {
        rows.push(fact(look, "Commands run", found.commands.to_string()));
    }
    if !found.tests.is_empty() {
        let passed = found.tests.iter().filter(|ok| **ok).count();
        let marks = Row::with_children(found.tests.iter().rev().take(24).rev().map(|&ok| {
            let (icon, ink) = if ok {
                (icons::CHECK, Ink::Done)
            } else {
                (icons::CLOSE, Ink::Danger)
            };
            ui::icon_ink(look, icon, ui::tokens::ICON_SM, ink)
        }))
        .spacing(2);
        let words = format!("{passed} passed, {} failed", found.tests.len() - passed);
        rows.push(
            column![
                ui::line(look, Role::Caption, Ink::Text3, "Test runs"),
                marks,
                ui::line(look, Role::Caption, Ink::Text3, words),
            ]
            .spacing(2)
            .into(),
        );
    }
    if let Some((prompts, allowed, denied)) = found.permissions {
        let plural = if prompts == 1 { "" } else { "s" };
        let mut words = format!("{prompts} prompt{plural}");
        if allowed + denied > 0 {
            words.push_str(&format!(" · {allowed} allowed here · {denied} denied here"));
        }
        rows.push(fact(look, "Permissions", words));
    }
    if rows.is_empty() {
        return None;
    }
    let open = !state.insights_closed;
    let chevron = if open {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };
    let title = row![
        ui::icon_btn(
            look,
            chevron,
            if open {
                "Hide insights"
            } else {
                "Show insights"
            },
            IconSize::Sm,
            false,
            Some(send(TimelineMsg::Insights)),
        ),
        ui::line(look, Role::Label, Ink::Text, "Insights"),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Alignment::Center);
    let mut section = Column::new().spacing(ui::tokens::SP2).push(title);
    if open {
        section = section.extend(rows);
    }
    Some(
        column![ui::card::seam(look), section, ui::card::seam(look)]
            .spacing(ui::tokens::SP2)
            .into(),
    )
}
