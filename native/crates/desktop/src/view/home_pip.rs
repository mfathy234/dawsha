//! Pip card shown on the Home board.

use crate::app::{App, Msg};
use crate::companion::Mood;
use crate::theme::Palette;
use crate::view::companion::{pip, pip_for};
use crate::view::home::card;
use iced::widget::{column, text, Column, Container};
use iced::Length;
use std::time::Instant;

const PIP_SIZE: f32 = 96.0;

pub(super) fn pip_card(app: &App, p: Palette) -> Container<'static, Msg> {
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
