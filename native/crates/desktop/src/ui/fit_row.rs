//! One line of facts that are shown whole or not at all: when they do not all fit, the least
//! important ones are left out and the rest keep their order.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// Where a child that is left out stands, far above the line.
const AWAY: f32 = -100_000.0;

struct FitRow<'a, M> {
    children: Vec<Element<'a, M>>,
    ranks: Vec<u8>,
    gap: f32,
}

/// The items in the order given, each with its rank: the lowest rank is kept longest.
pub fn fit_row<'a, M: 'a>(gap: f32, items: Vec<(u8, Element<'a, M>)>) -> Element<'a, M> {
    let (ranks, children) = items.into_iter().unzip();
    Element::new(FitRow {
        children,
        ranks,
        gap,
    })
}

fn shown(line: Layout<'_>, child: Layout<'_>) -> bool {
    child.bounds().y > line.bounds().y + AWAY / 2.0
}

impl<M> Widget<M, Theme, Renderer> for FitRow<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let free = layout::Limits::new(Size::ZERO, Size::new(f32::INFINITY, max.height));
        let nodes: Vec<layout::Node> = self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(child, tree)| child.as_widget_mut().layout(tree, renderer, &free))
            .collect();
        let mut order: Vec<usize> = (0..nodes.len()).collect();
        order.sort_by_key(|&i| self.ranks[i]);
        let mut used = 0.0;
        let mut kept = vec![false; nodes.len()];
        for i in order {
            let gap = if used > 0.0 { self.gap } else { 0.0 };
            let next = used + gap + nodes[i].size().width;
            if next > max.width {
                break;
            }
            used = next;
            kept[i] = true;
        }
        let height = nodes
            .iter()
            .fold(0.0_f32, |high, node| high.max(node.size().height));
        let mut x = 0.0;
        let placed = nodes
            .into_iter()
            .zip(kept)
            .map(|(node, kept)| {
                if !kept {
                    return node.move_to(Point::new(0.0, AWAY));
                }
                let at = Point::new(x, (height - node.size().height) / 2.0);
                x += node.size().width + self.gap;
                node.move_to(at)
            })
            .collect();
        layout::Node::with_children(Size::new(max.width, height), placed)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let children = self.children.iter_mut().zip(&mut tree.children);
        for ((child, tree), place) in children.zip(layout.children()) {
            if shown(layout, place) {
                child
                    .as_widget_mut()
                    .operate(tree, place, renderer, operation);
            }
        }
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
        let children = self.children.iter_mut().zip(&mut tree.children);
        for ((child, tree), place) in children.zip(layout.children()) {
            if shown(layout, place) {
                child.as_widget_mut().update(
                    tree, event, place, cursor, renderer, clipboard, shell, viewport,
                );
            }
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
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .filter(|(_, place)| shown(layout, *place))
            .map(|((child, tree), place)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, place, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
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
        let children = self.children.iter().zip(&tree.children);
        for ((child, tree), place) in children.zip(layout.children()) {
            if shown(layout, place) {
                child
                    .as_widget()
                    .draw(tree, renderer, theme, style, place, cursor, viewport);
            }
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let overlays: Vec<_> = self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .filter(|(_, place)| shown(layout, *place))
            .filter_map(|((child, tree), place)| {
                child
                    .as_widget_mut()
                    .overlay(tree, place, renderer, viewport, translation)
            })
            .collect();
        (!overlays.is_empty()).then(|| overlay::Group::with_children(overlays).overlay())
    }
}
