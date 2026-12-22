//! A horizontal divider that is dragged up and down to resize the pane above it.

use super::look::Look;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Renderer as _, Shell};
use iced::{Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme};

/// The smallest and largest height the pane above can take.
const RANGE: (f32, f32) = (90.0, 680.0);
/// The room the divider takes, and the grip drawn in the middle of it.
const HEIGHT: f32 = 8.0;
const GRIP: Size = Size::new(36.0, 2.0);

/// The pointer's height and the pane's height when the drag began.
#[derive(Default)]
struct Drag(Option<(f32, f32)>);

struct Splitter<'a, M> {
    height: f32,
    idle: Color,
    active: Color,
    on_change: Box<dyn Fn(f32) -> M + 'a>,
}

/// A draggable divider under a pane `height` pixels tall; dragging sends the new height.
pub fn height_grip<'a, M: Clone + 'a>(
    look: &Look,
    height: f32,
    on_change: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    Element::new(Splitter {
        height,
        idle: look.line,
        active: look.p.accent,
        on_change: Box::new(on_change),
    })
}

impl<M> Widget<M, Theme, Renderer> for Splitter<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Drag>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Drag::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fixed(HEIGHT))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let drag = tree.state.downcast_mut::<Drag>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(at) = cursor.position_over(layout.bounds()) {
                    drag.0 = Some((at.y, self.height));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((from, start)) = drag.0 {
                    let height = (start + position.y - from).clamp(RANGE.0, RANGE.1);
                    shell.publish((self.on_change)(height));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => drag.0 = None,
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if tree.state.downcast_ref::<Drag>().0.is_some() || cursor.is_over(layout.bounds()) {
            mouse::Interaction::ResizingVertically
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let held = tree.state.downcast_ref::<Drag>().0.is_some();
        let colour = if held || cursor.is_over(bounds) {
            self.active
        } else {
            self.idle
        };
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: (bounds.center_x() - GRIP.width / 2.0).round(),
                    y: (bounds.center_y() - GRIP.height / 2.0).round(),
                    width: GRIP.width,
                    height: GRIP.height,
                },
                border: Border {
                    radius: (GRIP.height / 2.0).into(),
                    ..Border::default()
                },
                ..renderer::Quad::default()
            },
            Background::Color(colour),
        );
    }
}
