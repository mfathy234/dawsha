//! The workshop: a small 3D building where every agent session is a worker at a desk. `facts` says who works where,
//! `building` and `people` turn that into coloured blocks, `crew` moves them, `camera` looks at them, `gpu` draws
//! them on the graphics card and `stage` is the widget that holds it all.

pub mod blocks;
mod building;
mod camera;
mod cat;
mod crew;
pub mod facts;
mod gpu;
mod labels;
mod math;
mod people;
mod picture;
pub mod stage;
#[cfg(test)]
mod tests;
mod weapon;

pub use facts::{Helper, Room, Who, Worker};
pub use stage::{stage, StageMsg, View};
