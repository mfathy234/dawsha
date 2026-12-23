//! Small coloured marks: highlight rows, colour squares and the colour an agent has in charts.

use super::Look;
use crate::pane::Kind;
use crate::settings::Theme;
use crate::theme::mark;
use dawsha_usage::agent::Agent;
use iced::widget::{container, stack, Space};
use iced::{Background, Border, Color, Element, Length};

fn fill(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A row with its highlight: a wash behind it and a bar at its start, moving no character.
pub fn highlighted<'a, M: 'a>(
    row: Element<'a, M>,
    color: Option<Color>,
    light: bool,
    height: Length,
) -> Element<'a, M> {
    let Some(tint) = color else {
        return row;
    };
    let wash = tint.scale_alpha(if light { 0.2 } else { 0.14 });
    let washed = container(row)
        .width(Length::Fill)
        .style(move |_| fill(wash, 0.0));
    let bar = container(Space::new().width(3.0).height(height)).style(move |_| fill(tint, 0.0));
    stack![washed, bar].into()
}

/// The colour an agent has in the usage chart.
pub fn agent_color(look: &Look, theme: Theme, agent: Agent) -> Color {
    match agent {
        Agent::Claude => mark(Kind::Claude, theme).1,
        Agent::Codex => look.p.text2,
        Agent::Agy => mark(Kind::Antigravity, theme).1,
    }
}
