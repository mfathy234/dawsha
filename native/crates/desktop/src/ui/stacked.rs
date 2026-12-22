//! Stacked columns with a value axis and a label under each column, with the legend that names the colours.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The height of the plot without the labels under it.
const PLOT: f32 = 150.0;
/// The width of the value axis.
const AXIS: f32 = 36.0;
const LABEL: f32 = 20.0;
/// The widest a column grows.
const WIDEST: f32 = 56.0;

/// One column: what its tooltip says, the label under it and its parts, bottom first.
pub struct StackBar {
    pub label: String,
    pub title: String,
    pub parts: Vec<(Color, f32)>,
}

/// The legend: a square of each colour with its name.
pub fn legend<'a, M: 'a>(look: &Look, keys: Vec<(Color, &'static str)>) -> Element<'a, M> {
    keys.into_iter()
        .fold(row![].spacing(SP3), |legend, (color, name)| {
            legend.push(
                row![
                    super::swatch(color, 10.0, 10.0, R_MICRO),
                    line(look, Role::Secondary, Ink::Text3, name)
                ]
                .spacing(SP1 + SP_H)
                .align_y(Vertical::Center),
            )
        })
        .into()
}

fn segment<'a, M: 'a>(color: Color, height: f32, top: bool, bottom: bool) -> Element<'a, M> {
    let round = |on: bool| if on { R_MICRO } else { 0.0 };
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: iced::border::Radius::default()
                    .top_left(round(top))
                    .top_right(round(top))
                    .bottom_left(round(bottom))
                    .bottom_right(round(bottom)),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn bar_column<'a, M: 'a>(look: &Look, bar: StackBar, max: f32) -> Element<'a, M> {
    let shown: Vec<(Color, f32)> = bar
        .parts
        .iter()
        .filter(|(_, value)| *value > 0.0)
        .map(|(color, value)| (*color, (value / max * PLOT).max(2.0)))
        .collect();
    let count = shown.len();
    let mut stack = column![].width(Length::Fill);
    for (index, (color, height)) in shown.into_iter().enumerate().rev() {
        stack = stack.push(segment(color, height, index + 1 == count, index == 0));
    }
    let plot = container(container(stack).max_width(WIDEST))
        .width(Length::Fill)
        .height(Length::Fixed(PLOT))
        .align_x(Horizontal::Center)
        .align_y(Vertical::Bottom);
    let plot = super::button::tip_on(look, plot, bar.title);
    column![
        plot,
        Space::new().height(Length::Fixed(1.0)),
        container(line(look, Role::Secondary, Ink::Text3, bar.label))
            .height(Length::Fixed(LABEL))
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Bottom),
    ]
    .width(Length::Fill)
    .into()
}

/// The chart. The axis shows the tallest column, half of it and zero, in whole numbers.
pub fn stacked_chart<'a, M: 'a>(look: &Look, bars: Vec<StackBar>) -> Element<'a, M> {
    let max = bars
        .iter()
        .map(|bar| bar.parts.iter().map(|(_, value)| value).sum::<f32>())
        .fold(0.0_f32, f32::max);
    let number = |value: f32| {
        if max <= 0.0 {
            String::new()
        } else if value.fract() == 0.0 {
            format!("{value:.0}")
        } else {
            format!("{value:.1}")
        }
    };
    let tick = |words: String| {
        container(line(look, Role::MonoSm, Ink::Text3, words))
            .width(Length::Fill)
            .align_x(Horizontal::Right)
    };
    let axis = column![
        tick(number(max)),
        Space::new().height(Length::Fill),
        tick(number(max / 2.0)),
        Space::new().height(Length::Fill),
        tick(if max > 0.0 { "0".into() } else { String::new() }),
    ]
    .width(Length::Fixed(AXIS))
    .height(Length::Fixed(PLOT + 8.0));
    let ceiling = max.max(1.0);
    let columns = bars.into_iter().fold(row![].spacing(SP1), |columns, bar| {
        columns.push(bar_column(look, bar, ceiling))
    });
    let baseline = container(super::card::seam(look)).padding(Padding::ZERO.top(PLOT));
    let columns = iced::widget::stack![columns, baseline];
    row![
        container(axis).padding(Padding::ZERO.bottom(LABEL - 8.0)),
        columns
    ]
    .spacing(SP3)
    .align_y(Vertical::Bottom)
    .into()
}
