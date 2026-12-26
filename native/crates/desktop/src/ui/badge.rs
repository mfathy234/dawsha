//! A count on the corner of a control, a little past its edge. A stack would cut what reaches out of the control.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::Tree;
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// How far the badge stands below the control's top, and past its end.
const TOP: f32 = 1.0;
const OUT: f32 = 2.0;

struct Badged<'a, M> {
    /// The control, then the badge.
    parts: [Element<'a, M>; 2],
}

/// `control` with `badge` on its top end corner. The control keeps its size and takes every press.
pub fn badged<'a, M: 'a>(
    control: impl Into<Element<'a, M>>,
    badge: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    Element::new(Badged {
        parts: [control.into(), badge.into()],
    })
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Badged<'a, M> {
    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }
    fn size(&self) -> Size<Length> {
        self.parts[0].as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let [control, badge] = &mut self.parts;
        let control = control
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = control.size();
        let loose = layout::Limits::new(Size::ZERO, Size::INFINITE);
        let badge = badge
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &loose);
        let at = Point::new(size.width + OUT - badge.size().width, TOP);
        layout::Node::with_children(size, vec![control, badge.move_to(at)])
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.parts[0].as_widget_mut().operate(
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
        self.parts[0].as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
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
        let mut places = layout.children();
        let (Some(control), Some(badge)) = (places.next(), places.next()) else {
            return;
        };
        self.parts[0].as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            control,
            cursor,
            viewport,
        );
        renderer.with_layer(*viewport, |renderer| {
            self.parts[1].as_widget().draw(
                &tree.children[1],
                renderer,
                theme,
                style,
                badge,
                cursor,
                viewport,
            );
        });
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.parts[0].as_widget().mouse_interaction(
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
        self.parts[0].as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}
