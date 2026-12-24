//! Small drawings of Home's data: the day's lane and bars, the column chart and the pull request's steps.

use super::bar::{bar, BarSize, Level};
use super::dash::{dot, edge};
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, plain, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::mouse;
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::widget::{column, container, row, stack, Canvas, Space};
use iced::{
    Background, Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme,
};

/// The ground of a day lane: an outlined, hatched track with a dashed line at now.
#[derive(Debug, Clone, Copy)]
struct Lane {
    line: Color,
    hatch: Color,
    now: Color,
    at: f32,
}

impl<M> canvas::Program<M> for Lane {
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
        let (w, h) = (bounds.width, bounds.height);
        let r = h / 2.0;
        let outline = Path::rounded_rectangle(
            Point::new(0.5, 0.5),
            Size::new((w - 1.0).max(0.0), h - 1.0),
            (r - 0.5).into(),
        );
        let mut x = r;
        while x < w - r {
            let lean = (h - 2.0).min(w - r - x);
            let stripe = Path::line(Point::new(x, h - 1.0), Point::new(x + lean, h - 1.0 - lean));
            frame.stroke(
                &stripe,
                Stroke::default().with_color(self.hatch).with_width(1.0),
            );
            x += 7.0;
        }
        frame.stroke(
            &outline,
            Stroke::default().with_color(self.line).with_width(1.0),
        );
        let at = (self.at * w).clamp(1.0, w - 1.0);
        frame.stroke(
            &Path::line(Point::new(at, 0.0), Point::new(at, h)),
            Stroke {
                line_dash: LineDash {
                    segments: &[4.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default().with_color(self.now).with_width(2.0)
            },
        );
        vec![frame.into_geometry()]
    }
}

/// A day lane `height` high with its bars placed over the ground; `now` is the share of the width that is now.
pub fn day_lane<'a, M: 'a>(
    look: &Look,
    height: f32,
    now: f32,
    bars: Vec<(super::placed::TrackSpot, Element<'a, M>)>,
) -> Element<'a, M> {
    let ground = Canvas::new(Lane {
        line: look.line,
        hatch: alpha(look.p.text, 9.0),
        now: alpha(look.p.accent, 70.0),
        at: now,
    })
    .width(Length::Fill)
    .height(Length::Fixed(height));
    stack![ground, super::placed::track(height, bars)].into()
}

/// How a session stands on its bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarState {
    Done,
    Working,
    Needs,
    Idle,
}

/// The dot of a state in the legend, and the colour it stands for.
pub fn legend_dot<'a, M: 'a>(look: &Look, state: BarState) -> Element<'a, M> {
    let color = match state {
        BarState::Done => mix(look.p.done, look.p.surface, 55.0),
        BarState::Working => look.p.accent,
        BarState::Needs => look.p.needs,
        BarState::Idle => look.p.text3,
    };
    dot(color, 10.0)
}

/// A session's bar on a lane, with its state written on it. With a message it opens the session.
pub fn day_bar<'a, M: Clone + 'a>(
    look: &Look,
    state: BarState,
    words: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let (fill, border) = match state {
        BarState::Done => (mix(look.p.done, look.p.surface, 30.0), Color::TRANSPARENT),
        BarState::Working => (look.p.accent, Color::TRANSPARENT),
        BarState::Needs => (look.needs_soft, alpha(look.p.needs, 45.0)),
        BarState::Idle => (look.p.raised, look.line),
    };
    let ink = if state == BarState::Working {
        look.p.on_accent
    } else {
        look.p.text
    };
    let face = container(plain(Role::Caption, words).color(ink))
        .clip(true)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let bar = super::press::press(face)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([0.0, SP2]))
        .on_press_maybe(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(match status {
                iced::widget::button::Status::Hovered => mix(look.p.text, fill, 6.0),
                iced::widget::button::Status::Pressed => mix(look.p.text, fill, 12.0),
                _ => fill,
            })),
            text_color: ink,
            border: edge(border, R_PILL),
            ..iced::widget::button::Style::default()
        });
    container(bar)
        .width(Length::Fill)
        .padding(Padding::from([4.0, 0.0]))
        .into()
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

/// One column of a chart: its share of the tallest, the label under it and whether it is the current one.
pub struct ChartColumn {
    pub share: f32,
    pub label: String,
    pub current: bool,
}

/// Columns `height` high with a label under each.
pub fn column_chart<'a, M: 'a>(
    look: &Look,
    columns: Vec<ChartColumn>,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    columns
        .into_iter()
        .fold(row![].spacing(3), |chart, item| {
            let tall = (item.share.clamp(0.0, 1.0) * height).round();
            let tone = if item.current {
                look.p.accent
            } else {
                alpha(look.p.accent, 45.0)
            };
            let bar = container(Space::new())
                .width(Length::Fill)
                .height(Length::Fixed(tall))
                .style(move |_| container::Style {
                    background: Some(Background::Color(tone)),
                    border: Border {
                        radius: 3.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            let ink = if item.current { Ink::Text } else { Ink::Text3 };
            chart.push(
                column![
                    container(bar)
                        .width(Length::Fill)
                        .height(Length::Fixed(height))
                        .align_y(Vertical::Bottom),
                    container(line(&look, Role::Caption, ink, item.label))
                        .height(Length::Fixed(14.0))
                        .width(Length::Fill)
                        .align_x(Horizontal::Center),
                ]
                .spacing(SP1)
                .width(Length::Fill),
            )
        })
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
