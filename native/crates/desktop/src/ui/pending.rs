//! What a card shows while its first read runs, and when that read failed.

use super::look::{Ink, Look};
use super::motion;
use super::tokens::*;
use super::typo::{tc, Role};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::widget::{column, row, Row, Space};
use iced::{
    window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
};
use std::time::Instant;

/// The height of one placeholder line.
const BAR: f32 = 12.0;
const LINES: [u16; 3] = [72, 56, 64];

/// The shape of what is being read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A short list.
    Lines,
    /// A big number over a row of columns this high.
    Chart(f32),
}

/// A flat placeholder bar the size of the text it stands for. It shows only when the read takes a moment.
pub fn skeleton<'a, M: 'a>(look: &Look, width: Length, height: f32) -> Element<'a, M> {
    Element::new(Placeholder {
        width,
        height,
        base: look.fill_neutral,
        radius: R_BADGE.min(height / 2.0),
    })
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

struct Placeholder {
    width: Length,
    height: f32,
    base: Color,
    radius: f32,
}

/// When the placeholder was first on screen.
#[derive(Default)]
struct Waiting {
    since: Option<Instant>,
}

impl Placeholder {
    fn shown(since: Option<Instant>) -> bool {
        motion::reduced() || since.is_some_and(|at| at.elapsed() >= motion::PLACEHOLDER_AFTER)
    }
}

impl<M> Widget<M, Theme, Renderer> for Placeholder {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Waiting>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Waiting::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, self.width, self.height)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return;
        }
        let waiting = tree.state.downcast_mut::<Waiting>();
        let since = *waiting.since.get_or_insert_with(Instant::now);
        if !Self::shown(waiting.since) {
            shell.request_redraw_at(since + motion::PLACEHOLDER_AFTER);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        if !Self::shown(tree.state.downcast_ref::<Waiting>().since) {
            return;
        }
        renderer.fill_quad(
            renderer::Quad {
                bounds: layout.bounds(),
                border: Border {
                    radius: self.radius.into(),
                    ..Border::default()
                },
                ..renderer::Quad::default()
            },
            Background::Color(self.base),
        );
    }
}
