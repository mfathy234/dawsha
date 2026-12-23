//! The guided tour's cut-out: everything but one rounded area is dimmed, and finding where the
//! named areas of the screen are.

use iced::advanced::widget::{operate, Id, Operation, Tree, Widget};
use iced::advanced::{layout, renderer, widget::operation::Outcome, Layout};
use iced::widget::container;
use iced::{mouse, Border, Color, Element, Length, Rectangle, Renderer, Size, Task, Theme};
use std::collections::HashMap;

/// Wider than any window, so the border round the hole covers all of it.
const REACH: f32 = 6000.0;

struct Find {
    wanted: Vec<(&'static str, Id)>,
    found: HashMap<&'static str, Rectangle>,
}

impl Operation<HashMap<&'static str, Rectangle>> for Find {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn Operation<HashMap<&'static str, Rectangle>>),
    ) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        let Some(id) = id else {
            return;
        };
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        if let Some((name, _)) = self.wanted.iter().find(|(_, wanted)| wanted == id) {
            self.found.entry(name).or_insert(bounds);
        }
    }

    fn finish(&self) -> Outcome<HashMap<&'static str, Rectangle>> {
        Outcome::Some(self.found.clone())
    }
}

/// Where the containers with these ids are; the ones not on screen are left out.
pub fn find(names: Vec<&'static str>) -> Task<HashMap<&'static str, Rectangle>> {
    operate(Find {
        wanted: names
            .into_iter()
            .map(|name| (name, Id::new(name)))
            .collect(),
        found: HashMap::new(),
    })
}

/// Names an area so that [`find`] can report where it is.
pub fn mark<'a, M: 'a>(name: &'static str, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content).id(Id::new(name)).into()
}

/// [`mark`] for the views the tour points at.
pub fn mark_view<'a, M: 'a>(label: &str, content: Element<'a, M>) -> Element<'a, M> {
    match label {
        "Files" => mark("tour-nav-Files", content),
        "Work" => mark("tour-nav-Work", content),
        _ => content,
    }
}

struct Spotlight {
    hole: Rectangle,
    radius: f32,
    dim: Color,
}

impl<M> Widget<M, Theme, Renderer> for Spotlight {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let area = layout.bounds();
        renderer.with_layer(area, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: self.hole.expand(REACH),
                    border: Border {
                        color: self.dim,
                        width: REACH,
                        radius: (self.radius + REACH).into(),
                    },
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        });
    }
}

/// Dims the window with `dim`, leaving `hole` clear. It takes no events.
pub fn spotlight<'a, M: 'a>(hole: Rectangle, radius: f32, dim: Color) -> Element<'a, M> {
    Element::new(Spotlight { hole, radius, dim })
}
