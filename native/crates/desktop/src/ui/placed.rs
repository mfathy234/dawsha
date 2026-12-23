//! Children placed by rule: the cards of the Home grid, each on its columns and rows, and marks spread along a
//! track by their share of its width.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// Where a child of a grid stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSpot {
    pub col: u16,
    pub row: u16,
    pub span: u16,
    pub rows: u16,
    /// As high as its content; only for a card alone on its rows. What it leaves free is taken up.
    pub natural: bool,
}

/// Where a mark stands on a track: its left edge at `at` (0 to 1) of the width. With a `width` share it is that
/// wide; without, it is as wide as its content and `anchor` (0 left, 0.5 middle, 1 right) says which part is at `at`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackSpot {
    pub at: f32,
    pub width: Option<f32>,
    pub anchor: f32,
}

enum Rule {
    Grid {
        columns: u16,
        row: f32,
        gap: f32,
        spots: Vec<GridSpot>,
    },
    Track {
        height: f32,
        spots: Vec<TrackSpot>,
    },
}

struct Placed<'a, M> {
    children: Vec<Element<'a, M>>,
    rule: Rule,
}

/// Cards on a grid of `columns`, with rows `row` high and `gap` between.
pub fn grid<'a, M: 'a>(
    columns: u16,
    row: f32,
    gap: f32,
    cards: Vec<(GridSpot, Element<'a, M>)>,
) -> Element<'a, M> {
    let (spots, children) = cards.into_iter().unzip();
    Element::new(Placed {
        children,
        rule: Rule::Grid {
            columns: columns.max(1),
            row,
            gap,
            spots,
        },
    })
}

/// Marks along a track `height` high.
pub fn track<'a, M: 'a>(height: f32, marks: Vec<(TrackSpot, Element<'a, M>)>) -> Element<'a, M> {
    let (spots, children) = marks.into_iter().unzip();
    Element::new(Placed {
        children,
        rule: Rule::Track { height, spots },
    })
}

/// The grid from its cells: (row, x, y, height, node), each moved up by the room freed above it.
fn grid_node(
    width: f32,
    cells: Vec<(u16, f32, f32, f32, layout::Node)>,
    freed: &[(u16, f32)],
) -> layout::Node {
    let mut height: f32 = 0.0;
    let nodes = cells
        .into_iter()
        .map(|(row, x, y, tall, node)| {
            let above: f32 = freed
                .iter()
                .filter(|(end, _)| *end <= row)
                .map(|(_, room)| *room)
                .sum();
            height = height.max(y - above + tall);
            node.move_to(Point::new(x, y - above))
        })
        .collect();
    layout::Node::with_children(Size::new(width, height), nodes)
}

impl<M> Widget<M, Theme, Renderer> for Placed<'_, M> {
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
        let width = limits.max().width;
        let count = self.children.len();
        let children = self.children.iter_mut().zip(&mut tree.children);
        match &self.rule {
            Rule::Grid {
                columns,
                row,
                gap,
                spots,
            } => {
                let mut nodes = Vec::with_capacity(count);
                let cell = ((width - gap * f32::from(columns - 1)) / f32::from(*columns)).max(0.0);
                // The row each shorter card ends on, and the room it left.
                let mut freed: Vec<(u16, f32)> = Vec::new();
                for ((child, tree), spot) in children.zip(spots) {
                    let across = |count: u16, unit: f32| {
                        f32::from(count) * unit + f32::from(count.saturating_sub(1)) * gap
                    };
                    let size = Size::new(across(spot.span, cell), across(spot.rows, *row));
                    let at = Point::new(
                        f32::from(spot.col) * (cell + gap),
                        f32::from(spot.row) * (row + gap),
                    );
                    let least = if spot.natural {
                        Size::new(size.width, 0.0)
                    } else {
                        size
                    };
                    let node = child.as_widget_mut().layout(
                        tree,
                        renderer,
                        &layout::Limits::new(least, size),
                    );
                    let tall = if spot.natural {
                        freed.push((spot.row + spot.rows, size.height - node.size().height));
                        node.size().height
                    } else {
                        size.height
                    };
                    nodes.push((spot.row, at.x, at.y, tall, node));
                }
                return grid_node(width, nodes, &freed);
            }
            Rule::Track {
                height: tall,
                spots,
            } => {
                let mut nodes = Vec::with_capacity(count);
                for ((child, tree), spot) in children.zip(spots) {
                    let limits = match spot.width {
                        // Exactly its share: a bar never says it lasted longer because its words are long.
                        Some(share) => {
                            let wide = (share * width).clamp(0.0, width);
                            layout::Limits::new(Size::new(wide, *tall), Size::new(wide, *tall))
                        }
                        None => layout::Limits::new(Size::ZERO, Size::new(width, *tall)),
                    };
                    let node = child.as_widget_mut().layout(tree, renderer, &limits);
                    let wide = node.size().width;
                    let x =
                        (spot.at * width - spot.anchor * wide).clamp(0.0, (width - wide).max(0.0));
                    let y = ((tall - node.size().height) / 2.0).max(0.0);
                    nodes.push(node.move_to(Point::new(x, y)));
                }
                layout::Node::with_children(Size::new(width, *tall), nodes)
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
                .for_each(|((child, tree), layout)| {
                    child
                        .as_widget_mut()
                        .operate(tree, layout, renderer, operation);
                });
        });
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
        for ((child, tree), layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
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
        for ((child, tree), layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            child
                .as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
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
            .map(|((child, tree), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
