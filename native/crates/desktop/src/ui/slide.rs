//! The selection indicator shared by the view switch, segmented controls and tabs: one pill
//! (or underline) drawn under a row of items that slides to the chosen item instead of jumping.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::animation::Animation;
use iced::{
    window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Shadow, Size,
    Theme, Vector,
};
use std::time::Instant;

/// What the indicator looks like.
#[derive(Debug, Clone, Copy)]
pub enum Mark {
    /// A filled pill behind the chosen item.
    Pill {
        fill: Color,
        edge: Color,
        radius: f32,
    },
    /// A bar along the bottom of the chosen item.
    Underline {
        color: Color,
        height: f32,
        inset: f32,
    },
}

/// A row of items with a sliding indicator. Build with [`slide`].
pub struct Slide<'a, M> {
    content: Element<'a, M>,
    selected: Option<usize>,
    mark: Mark,
}

/// `items` (a row whose children are the items) with `mark` under item `selected`.
pub fn slide<'a, M>(
    items: impl Into<Element<'a, M>>,
    selected: Option<usize>,
    mark: Mark,
) -> Slide<'a, M> {
    Slide {
        content: items.into(),
        selected,
        mark,
    }
}

#[derive(Default)]
struct State {
    from: Option<Rectangle>,
    to: Option<Rectangle>,
    progress: Option<Animation<bool>>,
}

fn lerp(a: Rectangle, b: Rectangle, t: f32) -> Rectangle {
    let f = |x: f32, y: f32| x + (y - x) * t;
    Rectangle {
        x: f(a.x, b.x),
        y: f(a.y, b.y),
        width: f(a.width, b.width),
        height: f(a.height, b.height),
    }
}

/// The chosen item's bounds, relative to the row so scrolling and moving windows do not animate.
fn target(layout: Layout<'_>, selected: Option<usize>) -> Option<Rectangle> {
    let row = layout.children().next()?;
    let origin = layout.bounds().position();
    let item = row.children().nth(selected?)?.bounds();
    Some(Rectangle {
        x: item.x - origin.x,
        y: item.y - origin.y,
        ..item
    })
}

impl State {
    fn current(&self, now: Instant) -> Option<Rectangle> {
        let to = self.to?;
        match (&self.from, &self.progress) {
            (Some(from), Some(p)) => Some(lerp(*from, to, p.interpolate(0.0, 1.0, now))),
            _ => Some(to),
        }
    }
    fn animating(&self, now: Instant) -> bool {
        self.progress.as_ref().is_some_and(|p| p.is_animating(now))
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Slide<'a, M> {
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
        self.content.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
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
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let now = Instant::now();
        let state = tree.state.downcast_mut::<State>();
        let goal = target(layout, self.selected);
        if goal != state.to {
            // Start from wherever the indicator is now, so an interrupted move retargets smoothly.
            state.from = match (state.current(now), goal) {
                (Some(here), Some(_)) => Some(here),
                _ => None,
            };
            state.progress = state
                .from
                .map(|_| motion::flag(false, motion::SLIDE).go(true, now));
            state.to = goal;
            shell.request_redraw();
        } else if state.animating(now)
            && matches!(event, Event::Window(window::Event::RedrawRequested(_)))
        {
            shell.request_redraw();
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
        let origin = layout.bounds().position();
        let at = state
            .current(Instant::now())
            .or_else(|| target(layout, self.selected));
        let content = |renderer: &mut Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout.children().next().unwrap(),
                cursor,
                viewport,
            );
        };
        // A pill sits under the items; an underline sits over them so a filled tab cannot hide it.
        let over = matches!(self.mark, Mark::Underline { .. });
        if over {
            content(renderer);
        }
        if let Some(r) = at {
            let r = Rectangle {
                x: r.x + origin.x,
                y: r.y + origin.y,
                ..r
            };
            let (bounds, fill, border) = match self.mark {
                Mark::Pill { fill, edge, radius } => (
                    r,
                    fill,
                    Border {
                        color: edge,
                        width: if edge.a > 0.0 { 1.0 } else { 0.0 },
                        radius: radius.into(),
                    },
                ),
                Mark::Underline {
                    color,
                    height,
                    inset,
                } => (
                    Rectangle {
                        x: r.x + inset,
                        y: r.y + r.height - height,
                        width: (r.width - inset * 2.0).max(0.0),
                        height,
                    },
                    color,
                    Border {
                        radius: (height / 2.0).into(),
                        ..Border::default()
                    },
                ),
            };
            // Over the items it needs its own layer, or the items' text would still be drawn on top.
            if over {
                renderer.with_layer(layout.bounds(), |renderer| {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds,
                            border,
                            shadow: Shadow::default(),
                            snap: true,
                        },
                        Background::Color(fill),
                    );
                });
            } else {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border,
                        shadow: Shadow::default(),
                        snap: true,
                    },
                    Background::Color(fill),
                );
            }
        }
        if !over {
            content(renderer);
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
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: 'a> From<Slide<'a, M>> for Element<'a, M> {
    fn from(slide: Slide<'a, M>) -> Self {
        Element::new(slide)
    }
}
