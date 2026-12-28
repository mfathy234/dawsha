//! The pill the news hangs in: it springs from one size to the next above the companion, or under the top bar,
//! stays inside the window wherever it hangs from, and fades its words in just after it begins to grow.

use super::look::Look;
use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::{
    touch, window, Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer,
    Size, Theme, Vector,
};
use std::time::{Duration, Instant};

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
/// What a pill grows from and shrinks back to.
const SEED: Size = Size::new(28.0, 20.0);
const FADE_AFTER: Duration = Duration::from_millis(70);
const FADE: Duration = Duration::from_millis(220);

/// Where the pill hangs.
#[derive(Debug, Clone, Copy)]
pub enum Anchor {
    /// Above this rectangle, or under it when there is no room above.
    Over(Rectangle),
    /// Its top middle.
    Top(Point),
}

impl Anchor {
    /// The pill `size` large in `window`, on the side chosen for its final size.
    fn place(self, size: Size, last: Size, window: Size) -> Rectangle {
        let (middle, top) = match self {
            Self::Over(pet) => {
                let above = pet.y - GAP - last.height >= GAP;
                let top = if above {
                    pet.y - GAP - size.height
                } else {
                    pet.y + pet.height + GAP
                };
                (pet.center_x(), top)
            }
            Self::Top(at) => (at.x, at.y),
        };
        let inside = |at: f32, far: f32, least: f32| at.min(far - least).max(least);
        Rectangle::new(
            Point::new(
                inside(middle - size.width / 2.0, window.width - size.width, MARGIN),
                inside(top, window.height - size.height, 0.0),
            ),
            size,
        )
    }
}

pub struct Island<'a, M> {
    content: Element<'a, M>,
    anchor: Anchor,
    look: Look,
    /// A new number is new words, which fade in.
    key: u64,
    leaving: Option<Instant>,
    on_hover: Box<dyn Fn(bool) -> M + 'a>,
    on_outside: Option<M>,
}

/// `content` in the pill.
pub fn island<'a, M>(
    look: &Look,
    anchor: Anchor,
    content: impl Into<Element<'a, M>>,
    key: u64,
    on_hover: impl Fn(bool) -> M + 'a,
) -> Island<'a, M> {
    Island {
        content: content.into(),
        anchor,
        look: *look,
        key,
        leaving: None,
        on_hover: Box::new(on_hover),
        on_outside: None,
    }
}

impl<M> Island<'_, M> {
    /// One that is leaving only shrinks away and takes no press.
    pub fn leaving(mut self, since: Option<Instant>) -> Self {
        self.leaving = since;
        self
    }

    /// Sent for a press anywhere else.
    pub fn on_outside(mut self, message: Option<M>) -> Self {
        self.on_outside = message;
        self
    }

    /// The pill as it is drawn now; none once it has left.
    fn now(&self, state: &State, window: Size) -> Option<Rectangle> {
        let grown = state.grown?;
        let size = match self.leaving {
            Some(since) if !motion::moving(since, motion::LEAVE) => return None,
            Some(since) => {
                let left = 1.0 - motion::eased(since, motion::LEAVE);
                Size::new(
                    SEED.width + (grown.to.width - SEED.width) * left,
                    SEED.height + (grown.to.height - SEED.height) * left,
                )
            }
            None => grown.size(),
        };
        Some(self.anchor.place(size, grown.to, window))
    }
}

#[derive(Default)]
struct State {
    grown: Option<Grown>,
    over: bool,
}

#[derive(Clone, Copy)]
struct Grown {
    key: u64,
    from: Size,
    to: Size,
    since: Instant,
    changed: Instant,
}

impl Grown {
    fn time(&self) -> Duration {
        let far = (self.to.width - self.from.width)
            .abs()
            .max((self.to.height - self.from.height).abs());
        motion::travel(far)
    }

    fn size(&self) -> Size {
        let t = motion::sprung(self.since, self.time());
        Size::new(
            motion::between(self.from.width, self.to.width, t),
            motion::between(self.from.height, self.to.height, t),
        )
    }

    fn moving(&self) -> bool {
        motion::moving(self.since, self.time()) || motion::moving(self.changed, FADE_AFTER + FADE)
    }
}

impl<'a, M: Clone + 'a> Widget<M, Theme, Renderer> for Island<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let window = limits.max();
        let room = Size::new((window.width - 2.0 * MARGIN).max(0.0), window.height);
        let child = self.content.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, room),
        );
        let to = child.size();
        let state = tree.state.downcast_mut::<State>();
        let now = Instant::now();
        let grown = state.grown.get_or_insert(Grown {
            key: self.key,
            from: SEED,
            to,
            since: now,
            changed: now,
        });
        if grown.to != to {
            // From wherever it stands, so a change halfway never jumps back.
            grown.from = grown.size();
            grown.to = to;
            grown.since = now;
        }
        if grown.key != self.key {
            grown.key = self.key;
            grown.changed = now;
        }
        let at = self.anchor.place(to, to, window).position();
        layout::Node::with_children(window, vec![child.move_to(at)])
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let redraw = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        let state = tree.state.downcast_mut::<State>();
        if let Some(since) = self.leaving {
            if redraw && motion::moving(since, motion::LEAVE) {
                shell.request_redraw();
            }
            return;
        }
        if redraw && state.grown.is_some_and(|grown| grown.moving()) {
            shell.request_redraw();
        }
        let shown = self.now(state, layout.bounds().size());
        let over = shown.is_some_and(|shown| cursor.is_over(shown));
        if over != state.over {
            state.over = over;
            shell.publish((self.on_hover)(over));
        }
        let pressed = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(touch::Event::FingerPressed { .. })
        );
        if pressed && !over {
            if let Some(message) = &self.on_outside {
                shell.publish(message.clone());
            }
        }
        let inner = if over {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            inner,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if pressed && over {
            shell.capture_event();
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let (Some(shown), Some(grown)) = (self.now(state, layout.bounds().size()), state.grown)
        else {
            return;
        };
        let radius = if shown.height > 90.0 {
            22.0
        } else {
            shown.height / 2.0
        };
        let face = super::card::overlay_style(&self.look, radius);
        let fill = self.look.p.pop;
        renderer.with_layer(*viewport, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: shown,
                    border: face.border,
                    shadow: face.shadow,
                    ..renderer::Quad::default()
                },
                Background::Color(fill),
            );
        });
        let child = layout.children().next().unwrap();
        let last = child.bounds();
        let shift = Vector::new(shown.center_x() - last.center_x(), shown.y - last.y);
        renderer.with_layer(shown, |renderer| {
            renderer.with_translation(shift, |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    child,
                    cursor - shift,
                    &last,
                );
            });
        });
        // The words cannot be made see-through, so the pill's own colour over them lifts off instead.
        let seen = match self.leaving {
            Some(since) => 1.0 - motion::eased(since, motion::LEAVE),
            None => motion::eased(grown.changed + FADE_AFTER, FADE),
        };
        if seen < 1.0 {
            let inner = Rectangle {
                x: shown.x + 1.0,
                y: shown.y + 1.0,
                width: (shown.width - 2.0).max(0.0),
                height: (shown.height - 2.0).max(0.0),
            };
            renderer.with_layer(shown, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: inner,
                        border: Border {
                            radius: radius.into(),
                            ..Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    Background::Color(Color {
                        a: fill.a * (1.0 - seen),
                        ..fill
                    }),
                );
            });
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let over = self.leaving.is_none()
            && self
                .now(state, layout.bounds().size())
                .is_some_and(|shown| cursor.is_over(shown));
        if !over {
            return mouse::Interaction::None;
        }
        self.content
            .as_widget()
            .mouse_interaction(
                &tree.children[0],
                layout.children().next().unwrap(),
                cursor,
                viewport,
                renderer,
            )
            .max(mouse::Interaction::Idle)
    }
}

impl<'a, M: Clone + 'a> From<Island<'a, M>> for Element<'a, M> {
    fn from(island: Island<'a, M>) -> Self {
        Element::new(island)
    }
}
