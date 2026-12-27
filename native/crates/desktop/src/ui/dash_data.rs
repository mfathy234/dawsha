//! Small drawings of Home's data: the day's lane and bars, the column chart and the pull request's steps.

use super::bar::{bar, BarSize, Level};
use super::dash::dot;
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::gradient::Linear;
use iced::mouse;
use iced::widget::canvas::{self, Frame};
use iced::widget::{column, container, row, Canvas, Space};
use iced::{
    Background, Border, Color, Degrees, Element, Gradient, Length, Padding, Point, Rectangle,
    Renderer, Size, Theme,
};

/// How thick a session's bar on the day is.
const DAY_BAR: f32 = 16.0;

/// One thin line down the lanes at now; `left` is the width of the names beside them.
#[derive(Debug, Clone, Copy)]
struct NowLine {
    color: Color,
    left: f32,
    at: f32,
}

impl<M> canvas::Program<M> for NowLine {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let track = (bounds.width - self.left).max(0.0);
        let at = (self.left + self.at * track).min(bounds.width - 1.0);
        frame.fill_rectangle(
            Point::new(at.floor(), 0.0),
            Size::new(1.0, bounds.height),
            self.color,
        );
        vec![frame.into_geometry()]
    }
}

/// The line at `at` (0 to 1) of the tracks, filling the area behind the lanes.
pub fn now_line<'a, M: 'a>(look: &Look, left: f32, at: f32) -> Element<'a, M> {
    Canvas::new(NowLine {
        color: look.line_strong,
        left,
        at,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// How a session stands on its bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarState {
    Done,
    Working,
    Needs,
    Idle,
}

fn state_color(look: &Look, state: BarState) -> Color {
    match state {
        BarState::Done => look.p.accent,
        BarState::Working => look.p.working,
        BarState::Needs => look.second_fill,
        BarState::Idle => look.p.text3,
    }
}

/// The dot of a state in the legend, in the colour of its bars.
pub fn legend_dot<'a, M: 'a>(look: &Look, state: BarState) -> Element<'a, M> {
    dot(state_color(look, state), 8.0)
}

/// A session's round bar on a lane, fading in to its state's colour. `words` show on hover; with a message it
/// opens the session.
pub fn day_bar<'a, M: Clone + 'a>(
    look: &Look,
    state: BarState,
    words: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let color = state_color(&look, state);
    let bar = super::press::press(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(DAY_BAR))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| {
            let lift = match status {
                iced::widget::button::Status::Hovered => 10.0,
                iced::widget::button::Status::Pressed => 18.0,
                _ => 0.0,
            };
            let end = mix(look.p.text, color, lift);
            let fade = Linear::new(Degrees(90.0))
                .add_stop(0.0, alpha(end, 30.0))
                .add_stop(1.0, end);
            iced::widget::button::Style {
                background: Some(Background::Gradient(Gradient::Linear(fade))),
                border: Border {
                    radius: R_PILL.into(),
                    ..Border::default()
                },
                ..iced::widget::button::Style::default()
            }
        });
    super::button::tip_on(&look, bar, words)
}

/// The hour now, written on the accent colour above the lanes.
pub fn now_chip<'a, M: 'a>(look: &Look, words: String) -> Element<'a, M> {
    let look = *look;
    container(line(&look, Role::Caption, Ink::OnAccent, words))
        .height(Length::Fixed(24.0))
        .padding(Padding::from([0.0, 9.0]))
        .align_y(Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.accent)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// One column of a chart: its share of the tallest, the label under it and whether it is the busiest one.
#[derive(Clone)]
pub struct ChartColumn {
    pub share: f32,
    pub label: String,
    pub peak: bool,
}

/// The widest a column is drawn.
const COLUMN: f32 = 40.0;
/// The nearest the middles of two labels may stand.
const LABEL_ROOM: f32 = 20.0;
const LABEL_HEIGHT: f32 = 16.0;
const EMPTY_MARK: f32 = 2.0;

/// Leaves out the labels that would run into the one before, `pitch` apart.
fn thinned(columns: Vec<ChartColumn>, pitch: f32) -> Vec<ChartColumn> {
    let mut last: Option<usize> = None;
    columns
        .into_iter()
        .enumerate()
        .map(|(at, mut item)| {
            if !item.label.is_empty() {
                if last.is_some_and(|last| (at - last) as f32 * pitch < LABEL_ROOM) {
                    item.label.clear();
                } else {
                    last = Some(at);
                }
            }
            item
        })
        .collect()
}

fn column_bar<'a, M: 'a>(look: &Look, share: f32, peak: bool, height: f32) -> Element<'a, M> {
    let look = *look;
    let empty = share <= 0.0;
    let tall = if empty {
        EMPTY_MARK
    } else {
        (share.min(1.0) * height).round().max(EMPTY_MARK)
    };
    let (top, foot) = if peak {
        (look.p.accent, alpha(look.key, 14.0))
    } else {
        (alpha(look.key, 50.0), alpha(look.key, 6.0))
    };
    let bar = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(tall))
        .max_width(COLUMN)
        .style(move |_| {
            let fade = Linear::new(Degrees(180.0))
                .add_stop(0.0, top)
                .add_stop(1.0, foot);
            let (background, radius) = if empty {
                (Background::Color(look.fill_neutral), 1.0.into())
            } else {
                let radius = iced::border::Radius {
                    top_left: R_CONTROL,
                    top_right: R_CONTROL,
                    ..iced::border::Radius::default()
                };
                (Background::Gradient(Gradient::Linear(fade)), radius)
            };
            container::Style {
                background: Some(background),
                border: Border {
                    radius,
                    ..Border::default()
                },
                ..container::Style::default()
            }
        });
    container(bar)
        .center_x(Length::Fill)
        .height(Length::Fixed(height))
        .align_y(Vertical::Bottom)
        .into()
}

/// Columns `height` high with a label under each, as many labels as have room.
pub fn column_chart<'a, M: 'a>(
    look: &Look,
    columns: Vec<ChartColumn>,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    iced::widget::responsive(move |size| {
        let pitch = size.width / columns.len().max(1) as f32;
        let gap = if pitch > 24.0 { SP2 } else { SP_H };
        thinned(columns.clone(), pitch)
            .into_iter()
            .fold(row![].spacing(gap), |chart, item| {
                let ink = if item.peak { Ink::Text } else { Ink::Text3 };
                chart.push(
                    column![
                        column_bar(&look, item.share, item.peak, height),
                        container(line(&look, Role::Caption, ink, item.label))
                            .height(Length::Fixed(LABEL_HEIGHT))
                            .center_x(Length::Fill),
                    ]
                    .spacing(SP2)
                    .width(Length::Fill),
                )
            })
            .into()
    })
    .height(Length::Fixed(height + SP2 + LABEL_HEIGHT))
    .into()
}

/// One step of a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Done,
    Active,
    Failed,
    Waiting,
}

/// A 6 px mark for one step.
pub fn step_bar<'a, M: 'a>(look: &Look, step: Step) -> Element<'a, M> {
    let color = match step {
        Step::Active => return bar(look, Some(1.0), BarSize::Sm, Level::Normal, false),
        Step::Done => look.p.done,
        Step::Failed => look.p.err,
        Step::Waiting => look.line_strong,
    };
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(6.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
