//! The pieces drawn over a terminal: full-pane panels, thin bars and marks, floating boxes and inline images.

use super::look::{Ink, Look};
use iced::widget::canvas::{self, Canvas};
use iced::widget::image::Handle;
use iced::widget::{container, Space};
use iced::{mouse, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme};

/// A panel that covers the whole terminal.
pub fn term_cover<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.terminal.background;
    iced::widget::opaque(
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::background(fill)),
    )
}

/// A line pinned over the terminal's top rows.
pub fn term_strip<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.surface;
    iced::widget::opaque(
        container(content)
            .width(Length::Fill)
            .height(Length::Fixed(24.0))
            .padding(Padding::ZERO.left(16.0).right(8.0))
            .align_y(iced::alignment::Vertical::Center)
            .style(move |_| container::background(fill)),
    )
}

/// A floating box: the selection bar, the outline, a line's time.
pub fn term_pop<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    iced::widget::opaque(
        container(content)
            .padding(2)
            .style(move |_| super::card::overlay_style(&look, super::tokens::R_CONTROL)),
    )
}

/// One turn of the session summary.
pub fn term_card<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let fill = look.p.raised;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([8.0, 12.0]))
        .style(move |_| container::Style {
            border: iced::border::rounded(super::tokens::R_CARD),
            ..container::background(fill)
        })
        .into()
}

/// A solid rectangle: the gutter line and the ticks.
pub fn term_mark<'a, M: 'a>(look: &Look, ink: Ink, width: f32, height: f32) -> Element<'a, M> {
    let fill = look.ink(ink);
    container(Space::new())
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .style(move |_| container::background(fill))
        .into()
}

/// The tint over the rows a jump landed on.
pub fn term_flash<'a, M: 'a>(look: &Look, height: f32) -> Element<'a, M> {
    let fill = super::look::alpha(look.p.accent, 22.0);
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .style(move |_| container::background(fill))
        .into()
}

/// An image and the cells of it that are still on screen, both in pixels of the terminal.
pub struct ImagePiece {
    pub handle: Handle,
    pub image: Rectangle,
    pub cells: Rectangle,
}

struct Images(Vec<ImagePiece>);

impl<M> canvas::Program<M> for Images {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let whole = Rectangle::new(Point::ORIGIN, bounds.size());
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        for piece in &self.0 {
            let Some(cells) = piece.cells.intersection(&whole) else {
                continue;
            };
            frame.with_clip(cells, |frame| {
                frame.draw_image(
                    Rectangle::new(
                        Point::new(piece.image.x, piece.image.y),
                        Size::new(piece.image.width, piece.image.height),
                    ),
                    &piece.handle,
                );
            });
        }
        vec![frame.into_geometry()]
    }
}

pub fn term_images<'a, M: 'a>(pieces: Vec<ImagePiece>) -> Element<'a, M> {
    Canvas::new(Images(pieces))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
