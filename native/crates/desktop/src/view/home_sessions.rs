//! Session cards shown on the Home board.

use super::*;
use crate::home::{card_state, group_cards, CardState, SessionCard};
use crate::home_peek::preview_lines;
use iced::widget::column;

pub(super) fn session_groups(app: &App) -> CardGroups {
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

pub(super) fn header(groups: &CardGroups, p: Palette) -> Element<'static, Msg> {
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

pub(super) fn sessions_card(app: &App, groups: &CardGroups, p: Palette) -> Container<'static, Msg> {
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
pub fn tone_of(state: CardState, p: Palette) -> Color {
    state_color(state, p)
}

/// A small outlined label, such as a window's name or a state.
pub fn chip(label: String, color: Color, p: Palette) -> Element<'static, Msg> {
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
