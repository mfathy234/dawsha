//! What a card shows while its first read runs, and when that read failed.

use super::look::{mix, Ink, Look};
use super::motion;
use super::tokens::*;
use super::typo::{tc, Role};
use iced::widget::canvas::{self, gradient, Frame, Path};
use iced::widget::{column, row, Canvas, Row, Space};
use iced::{mouse, window, Color, Element, Event, Length, Point, Rectangle, Renderer, Theme};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const SHIMMER: Duration = Duration::from_millis(1600);
const FRAME: Duration = Duration::from_millis(50);
/// The height of one placeholder line.
const BAR: f32 = 12.0;
const LINES: [u16; 3] = [72, 56, 64];

static START: OnceLock<Instant> = OnceLock::new();

/// The shape of what is being read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A short list.
    Lines,
    /// A big number over a row of columns this high.
    Chart(f32),
}

/// A placeholder bar the size of the text it stands for, with a slow shimmer.
pub fn skeleton<'a, M: 'a>(look: &Look, width: Length, height: f32) -> Element<'a, M> {
    Canvas::new(Shimmer {
        base: look.fill_neutral,
        shine: mix(look.p.text, look.p.surface, 10.0),
        radius: R_BADGE.min(height / 2.0),
    })
    .width(width)
    .height(Length::Fixed(height))
    .into()
}

/// The placeholder of a card that has not had its first answer.
pub fn card_loading<'a, M: 'a>(look: &Look, shape: Shape) -> Element<'a, M> {
    match shape {
        Shape::Lines => LINES
            .iter()
            .fold(column![].spacing(SP3), |lines, percent| {
                lines.push(row![
                    skeleton(look, Length::FillPortion(*percent), BAR),
                    Space::new().width(Length::FillPortion(100 - *percent)),
                ])
            })
            .padding([SP2, 0.0])
            .width(Length::Fill)
            .into(),
        Shape::Chart(height) => {
            let columns = [0.4, 0.7, 0.55, 0.9, 0.65, 0.3, 0.2]
                .iter()
                .fold(Row::new().spacing(3), |chart, share| {
                    chart.push(skeleton(look, Length::Fill, (height * share).round()))
                })
                .height(Length::Fixed(height))
                .align_y(iced::Alignment::End);
            column![skeleton(look, Length::Fixed(96.0), 20.0), columns]
                .spacing(SP3)
                .width(Length::Fill)
                .into()
        }
    }
}

/// A read that failed: what was not read, and a way to ask again.
pub fn card_failed<'a, M: Clone + 'a>(
    look: &Look,
    sentence: impl Into<String>,
    retry: M,
) -> Element<'a, M> {
    column![
        tc(look, Role::Secondary, Ink::Danger, sentence.into()),
        super::btn(look, super::Kind::Default, "Retry")
            .size(super::Size::Sm)
            .on_press(retry),
    ]
    .spacing(SP2)
    .into()
}

struct Shimmer {
    base: Color,
    shine: Color,
    radius: f32,
}

impl<M> canvas::Program<M> for Shimmer {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let drawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        (drawn && !motion::reduced())
            .then(|| canvas::Action::request_redraw_at(Instant::now() + FRAME))
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let shape = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), self.radius.into());
        if motion::reduced() {
            frame.fill(&shape, self.base);
        } else {
            let elapsed = START.get_or_init(Instant::now).elapsed();
            let phase = (elapsed.as_secs_f32() / SHIMMER.as_secs_f32()).fract();
            let band = bounds.width.max(80.0);
            let from = -band + phase * (bounds.width + band);
            let sweep = gradient::Linear::new(Point::new(from, 0.0), Point::new(from + band, 0.0))
                .add_stop(0.0, self.base)
                .add_stop(0.5, self.shine)
                .add_stop(1.0, self.base);
            frame.fill(&shape, sweep);
        }
        vec![frame.into_geometry()]
    }
}
