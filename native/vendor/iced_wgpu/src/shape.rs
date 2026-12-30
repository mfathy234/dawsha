//! Dawsha: how a theme draws its boxes.
use crate::core::Background;
use crate::core::renderer::Quad;

use std::cell::Cell;

/// Draws a box as one or more others, each given to the last argument.
pub type Shape = fn(Quad, Background, &mut dyn FnMut(Quad, Background));

thread_local! {
    static SHAPE: Cell<Option<Shape>> = const { Cell::new(None) };
}

/// The shape boxes are drawn with now; none draws them as they are.
pub fn current() -> Option<Shape> {
    SHAPE.get()
}

/// Draws the boxes that follow with `shape`, and returns the one before.
pub fn replace(shape: Option<Shape>) -> Option<Shape> {
    SHAPE.replace(shape)
}
