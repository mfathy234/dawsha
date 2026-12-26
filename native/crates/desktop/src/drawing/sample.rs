//! The small drawing on the chooser's card.

use super::history::Items;
use super::model::{Ink, Item, Mark, Shape, Weight};
use super::svg::{self, Colors};
use std::sync::Arc;

type Points = [(f32, f32)];

fn mark(c: Ink, shape: Shape) -> Arc<Item> {
    Arc::new(Item::new(Mark {
        c,
        w: Weight::Thin,
        shape,
    }))
}

fn stroke(c: Ink, points: &Points) -> Arc<Item> {
    let p = points.iter().map(|&(x, y)| [x, y]).collect();
    mark(c, Shape::Stroke { p })
}

fn frame(c: Ink, a: (f32, f32), b: (f32, f32)) -> Arc<Item> {
    let shape = Shape::Box {
        a: [a.0, a.1],
        b: [b.0, b.1],
    };
    mark(c, shape)
}

/// A frame, a named box, a circle and a trail by hand, and an arrow.
pub fn document(colors: &Colors) -> String {
    let circle = [
        (30.0, 52.0),
        (38.0, 41.0),
        (54.0, 40.0),
        (68.0, 49.0),
        (66.0, 63.0),
        (52.0, 72.0),
        (36.0, 68.0),
        (29.0, 58.0),
        (30.0, 52.0),
    ];
    let trail = [
        (38.0, 116.0),
        (52.0, 110.0),
        (66.0, 104.0),
        (84.0, 105.0),
        (94.0, 94.0),
        (108.0, 90.0),
        (112.0, 76.0),
        (124.0, 66.0),
    ];
    let words = Shape::Words {
        at: [139.0, 48.0],
        s: "Till".to_string(),
    };
    let arrow = Shape::Arrow {
        a: [180.0, 108.0],
        b: [161.0, 64.0],
    };
    let items: Items = [
        frame(Ink::Ink, (10.0, 10.0), (204.0, 132.0)),
        frame(Ink::Blue, (116.0, 26.0), (188.0, 58.0)),
        mark(Ink::Blue, words),
        stroke(Ink::Ink, &circle),
        stroke(Ink::Amber, &trail),
        mark(Ink::Red, arrow),
    ]
    .into_iter()
    .collect();
    svg::document(&items, colors)
}
