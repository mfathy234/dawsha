//! Hand drawing in notes: the model, its file, the block a note holds for it, the editor and its sheet.

pub mod block;
pub mod canvas;
pub mod editor;
pub mod history;
mod icons;
pub mod lifecycle;
pub mod model;
pub mod parts;
pub mod store;
pub mod stroke;
pub mod svg;

/// The id of the box words are typed into.
pub const WORDS_ID: &str = "drawing-words";

#[cfg(test)]
mod tests;
