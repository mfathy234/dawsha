//! Two pictures on one place, split by a line: the committed version to its left, the working file to its right.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{image, mouse, renderer};
use iced::widget::image::Handle;
use iced::{Color, Element, Length, Rectangle, Renderer, Size, Theme};

struct Wipe {
    before: Handle,
    after: Handle,
    split: f32,
    line: Color,
}

/// `before` over `after`, shown up to `split` percent of the picture's width.
pub fn wipe<'a, M: 'a>(before: Handle, after: Handle, split: u8, line: Color) -> Element<'a, M> {
    Element::new(Wipe {
        before,
        after,
        split: f32::from(split.min(100)) / 100.0,
        line,
    })
}

/// Where a picture of `natural` size sits in `area`: centred, never larger than it is.
fn fit(renderer: &Renderer, handle: &Handle, area: Rectangle) -> Option<Rectangle> {
    let natural = image::Renderer::measure_image(renderer, handle)?;
    let (width, height) = (natural.width as f32, natural.height as f32);
    let scale = (area.width / width).min(area.height / height).min(1.0);
    let size = Size::new(width * scale, height * scale);
    Some(Rectangle {
        x: area.x + (area.width - size.width) / 2.0,
        y: area.y + (area.height - size.height) / 2.0,
        width: size.width,
        height: size.height,
    })
}

fn picture(handle: &Handle) -> image::Image<Handle> {
    image::Image {
        handle: handle.clone(),
        border_radius: Default::default(),
        filter_method: image::FilterMethod::Linear,
        rotation: iced::Radians(0.0),
        opacity: 1.0,
        snap: true,
    }
}

impl<M> Widget<M, Theme, Renderer> for Wipe {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let area = layout.bounds();
        let Some(after) = fit(renderer, &self.after, area) else {
            return;
        };
        let before = fit(renderer, &self.before, area).unwrap_or(after);
        let frame = after.union(&before);
        let at = frame.x + frame.width * self.split;
        let right = Rectangle {
            x: at,
            width: (frame.x + frame.width - at).max(0.0),
            ..frame
        };
        let left = Rectangle {
            width: (at - frame.x).max(0.0),
            ..frame
        };
        for (handle, place, shown) in [(&self.after, after, right), (&self.before, before, left)] {
            iced::advanced::Renderer::with_layer(renderer, shown, |renderer| {
                image::Renderer::draw_image(renderer, picture(handle), place, shown);
            });
        }
        iced::advanced::Renderer::with_layer(renderer, frame, |renderer| {
            iced::advanced::Renderer::fill_quad(
                renderer,
                renderer::Quad {
                    bounds: Rectangle {
                        x: at - 1.0,
                        width: 2.0,
                        ..frame
                    },
                    ..renderer::Quad::default()
                },
                self.line,
            );
        });
    }
}
