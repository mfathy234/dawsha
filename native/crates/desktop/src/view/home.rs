//! The Home board: the greeting and the counts of sessions by state, the session cards, Pip, today's work recap and the
//! usage. The numbers come from `home` and `home_data`; this file only draws them in Quiet Slate.

use crate::app::{App, Msg};
use crate::companion::Mood;
use crate::home::{
    bar_heights, card_state, changes_text, group_cards, span_text, CardGroups, CardState,
    SessionCard,
};
use crate::home_data::HomeUsage;
use crate::home_peek::preview_lines;
use crate::theme::{Palette, GAP, RADIUS_POP};
use chrono::{Local, Timelike};
use dawsha_agents::scan::Agent;
use dawsha_recap::work_recap::{RecapRow, TodayRecap};
use iced::widget::{
    button, column, container, row, scrollable, text, Column, Container, Row, Space,
};
use iced::{Border, Color, Element, Length, Padding};
use std::time::Instant;

use super::companion::{pip, pip_for};
use super::home_day::day_card;
use super::home_limits::limits_card;
use super::home_needs::needs_card;
use super::home_ports::ports_card;
use super::home_pr::pr_card;
use super::home_upnext::upnext_card;
use super::panel::note;
use super::widgets::{bold, mark_view, row_style, surface};

const PIP_SIZE: f32 = 96.0;
const BAR_PX: f32 = 96.0;
const BAR_WIDTH: f32 = 6.0;
const TILE_COUNT: usize = 3;

pub(super) fn home_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let groups = session_groups(app);
    let body = column![
        header(&groups, p),
        row![
            sessions_card(app, &groups, p).width(Length::FillPortion(3)),
            pip_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
        row![
            limits_card(app, p).width(Length::FillPortion(3)),
            upnext_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
        day_card(app, p),
        ports_card(app, p),
        row![
            needs_card(app, p).width(Length::FillPortion(3)),
            pr_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
        row![
            recap_card(app, p).width(Length::FillPortion(3)),
            usage_card(app, p).width(Length::FillPortion(2)),
        ]
        .spacing(GAP),
    ]
    .spacing(GAP)
    .padding(Padding::from(20.0));
    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn session_groups(app: &App) -> CardGroups {
    let cards = app
        .panes
        .iter()
        .enumerate()
        .filter(|(_, pane)| pane.kind.agent().is_some())
        .map(|(index, pane)| SessionCard {
            pane: index,
            title: pane.name.clone(),
            agent: pane.kind.label(),
            state: card_state(pane.activity, pane.ended()),
        })
        .collect();
    group_cards(cards)
}

fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=4 => "Working late",
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

fn header(groups: &CardGroups, p: Palette) -> Element<'static, Msg> {
    let now = Local::now();
    let title = column![
        text(greeting(now.hour()))
            .size(22)
            .font(bold())
            .color(p.text),
        text(now.format("%A, %B %-d").to_string())
            .size(12)
            .color(p.text3),
    ]
    .spacing(2);
    let pills = row![
        pill("need you", groups.needs.len(), p.needs, p),
        pill("working", groups.working.len(), p.working, p),
        pill("done", groups.done.len(), p.accent, p),
    ]
    .spacing(8);
    row![
        title,
        Space::new().width(Length::Fill),
        pills,
        text(now.format("%H:%M").to_string())
            .size(13)
            .color(p.text2),
    ]
    .spacing(16)
    .align_y(iced::Alignment::Center)
    .into()
}

fn pill(label: &'static str, count: usize, tone: Color, p: Palette) -> Element<'static, Msg> {
    let color = if count > 0 { tone } else { p.text3 };
    text(format!("{count} {label}"))
        .size(12)
        .color(color)
        .into()
}

fn sessions_card(app: &App, groups: &CardGroups, p: Palette) -> Container<'static, Msg> {
    let theme = app.settings.theme;
    let mut body = Column::new().spacing(12);
    if groups.is_empty() {
        body = body.push(note("No sessions open. Start one from the bar above.", p));
    }
    for state in [
        CardState::Needs,
        CardState::Working,
        CardState::Idle,
        CardState::Done,
    ] {
        let cards = groups.group(state);
        if cards.is_empty() {
            continue;
        }
        let mut list = Column::new().spacing(4).push(
            text(format!("{} · {}", state.label(), cards.len()))
                .size(11)
                .color(p.text3),
        );
        for card in cards {
            let kind = app.panes.get(card.pane).map(|pane| pane.kind);
            let peek = peek_lines(app, card, state);
            list = list.push(session_button(kind, theme, card, &peek, p));
        }
        body = body.push(list);
    }
    card("Sessions", body, p)
}

fn state_color(state: CardState, p: Palette) -> Color {
    match state {
        CardState::Needs => p.needs,
        CardState::Working => p.working,
        CardState::Idle => p.text3,
        CardState::Done => p.text2,
    }
}

/// The last lines a working session printed, shown under its card; other cards show none.
fn peek_lines(app: &App, card: &SessionCard, state: CardState) -> Vec<String> {
    if state != CardState::Working {
        return Vec::new();
    }
    app.panes
        .get(card.pane)
        .map_or_else(Vec::new, |pane| preview_lines(&pane.reading_lines()))
}

/// The colour of a card's state, for the chips and the day timeline alike.
pub(super) fn tone_of(state: CardState, p: Palette) -> Color {
    state_color(state, p)
}

/// A small outlined label, such as a window's name or a state.
pub(super) fn chip(label: String, color: Color, p: Palette) -> Element<'static, Msg> {
    container(text(label).size(10).color(color))
        .padding(Padding::from([1.0, 6.0]))
        .style(move |_| surface(p.surface, Some(rounded(color))))
        .into()
}

fn session_button(
    kind: Option<crate::pane::Kind>,
    theme: crate::settings::Theme,
    card: &SessionCard,
    peek: &[String],
    p: Palette,
) -> Element<'static, Msg> {
    let marker = kind.map(|kind| mark_view(kind, theme));
    let mut details = column![
        text(card.title.clone()).size(13).color(p.text),
        text(format!("{} · {}", card.agent, card.state.label()))
            .size(11)
            .color(state_color(card.state, p)),
    ]
    .width(Length::Fill);
    for line in peek {
        details = details.push(
            text(line.clone())
                .size(11)
                .font(iced::Font::MONOSPACE)
                .color(p.text3),
        );
    }
    let content = row![marker.unwrap_or_else(|| Space::new().into()), details]
        .spacing(8)
        .align_y(iced::Alignment::Center);
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([5.0, 6.0]))
        .style(move |_, status| row_style(p, status, false))
        .on_press(Msg::HomeOpen(card.pane))
        .into()
}

fn pip_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let now = Instant::now();
    let body = column![
        pip(pip_for(app, now), PIP_SIZE),
        text(mood_label(app.companion.mood(now)))
            .size(13)
            .color(p.text),
        text("Click Pip to see the session that needs you.")
            .size(11)
            .color(p.text3),
    ]
    .spacing(8)
    .align_x(iced::alignment::Horizontal::Center)
    .width(Length::Fill);
    card("Pip", Column::new().push(body), p)
}

fn mood_label(mood: Mood) -> &'static str {
    match mood {
        Mood::Idle => "Resting",
        Mood::Working => "Watching",
        Mood::Waiting => "Calling you",
        Mood::Sleeping => "Napping",
    }
}

fn recap_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let mut body = Column::new().spacing(10);
    if let Some(error) = &app.home.recap_error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    match &app.home.recap {
        None if app.home.recap_error.is_none() => {
            body = body.push(note("Reading today’s sessions…", p))
        }
        None => {}
        Some(recap) => body = body.push(recap_rows(recap, p)),
    }
    card("What I worked on", body, p)
}

fn recap_rows(recap: &TodayRecap, p: Palette) -> Column<'static, Msg> {
    if recap.rows.is_empty() {
        return Column::new().push(note("No sessions yet today.", p));
    }
    let mut list = Column::new().spacing(8).push(
        text(format!(
            "You worked {} over {} session{}.",
            span_text(recap.total_ms),
            recap.rows.len(),
            if recap.rows.len() == 1 { "" } else { "s" }
        ))
        .size(12)
        .color(p.text2),
    );
    for item in &recap.rows {
        list = list.push(recap_row(item, p));
    }
    list
}

fn recap_row(item: &RecapRow, p: Palette) -> Element<'static, Msg> {
    container(
        column![
            text(item.title.clone()).size(13).color(p.text),
            text(format!(
                "{} · {} · {}",
                item.project,
                agent_name(item.agent),
                span_text(item.active_ms)
            ))
            .size(11)
            .color(p.text3),
            text(changes_text(item.files, item.added, item.removed))
                .size(11)
                .color(p.text2),
        ]
        .spacing(2),
    )
    .padding(Padding::from([6.0, 8.0]))
    .width(Length::Fill)
    .style(move |_| surface(p.raised, Some(rounded(p.line))))
    .into()
}

fn agent_name(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude Code",
        Agent::Codex => "Codex",
        Agent::Agy => "Antigravity",
    }
}

fn usage_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let mut body = Column::new().spacing(12);
    if let Some(error) = &app.home.usage_error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    match &app.home.usage {
        None if app.home.usage_error.is_none() => body = body.push(note("Reading usage…", p)),
        None => {}
        Some(usage) => body = usage_body(body, usage, p),
    }
    card("Usage", body, p)
}

fn usage_body(body: Column<'static, Msg>, usage: &HomeUsage, p: Palette) -> Column<'static, Msg> {
    let mut tiles = Row::new().spacing(14);
    for tile in usage.view.today.tiles.iter().take(TILE_COUNT) {
        tiles = tiles.push(
            column![
                text(tile.label.clone()).size(11).color(p.text3),
                text(tile.value.clone()).size(16).font(bold()).color(p.text),
            ]
            .spacing(2),
        );
    }
    let hour = Local::now().hour() as usize;
    body.push(tiles)
        .push(hourly_chart(&usage.hourly, hour, p))
        .push(week_line(usage, p))
}

fn week_line(usage: &HomeUsage, p: Palette) -> Element<'static, Msg> {
    let value = usage
        .view
        .week
        .tiles
        .first()
        .map(|tile| format!("Last 7 days: {}", tile.value))
        .unwrap_or_default();
    text(value).size(12).color(p.text2).into()
}

/// One bar per hour of today, drawn from the bottom; the current hour is in the accent color.
fn hourly_chart(values: &[f64], current: usize, p: Palette) -> Element<'static, Msg> {
    let heights = bar_heights(values, BAR_PX);
    let bars = heights
        .iter()
        .enumerate()
        .map(|(hour, height)| -> Element<'static, Msg> {
            let tone = if hour == current { p.accent } else { p.working };
            column![
                Space::new().height(Length::Fixed(BAR_PX - height)),
                container(Space::new())
                    .width(Length::Fixed(BAR_WIDTH))
                    .height(Length::Fixed(*height))
                    .style(move |_| surface(tone, None)),
            ]
            .into()
        });
    Row::with_children(bars)
        .spacing(2)
        .align_y(iced::Alignment::End)
        .into()
}

pub(super) fn card(
    title: &'static str,
    body: Column<'static, Msg>,
    p: Palette,
) -> Container<'static, Msg> {
    container(column![text(title).size(13).font(bold()).color(p.text), body].spacing(12))
        .padding(14)
        .width(Length::Fill)
        .style(move |_| surface(p.surface, Some(rounded(p.line))))
}

pub(super) fn rounded(color: Color) -> Border {
    Border {
        color,
        width: 1.0,
        radius: RADIUS_POP.into(),
    }
}
