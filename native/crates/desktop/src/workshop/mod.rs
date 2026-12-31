//! The workshop: a small 3D building where every agent session is a worker at a desk. `facts` says who works where,
//! `building`, `office` and `people` turn that into coloured blocks, `crew` moves them, `camera` looks at them, `gpu` draws
//! them on the graphics card and `stage` is the widget that holds it all.

pub mod blocks;
mod building;
mod camera;
mod card_print;
mod cat;
pub mod choice;
mod crew;
mod darts;
mod drag;
pub mod facts;
mod figure;
mod gpu;
mod gpu_figures;
mod keep;
mod labels;
mod leisure;
#[cfg(test)]
mod life_tests;
mod looks;
#[cfg(test)]
mod looks_tests;
mod math;
mod office;
mod people;
mod persons;
mod picture;
mod planners;
pub mod planning;
mod planning_draw;
pub mod review;
mod scenery;
pub mod sign;
pub mod slate;
mod staff;
#[cfg(test)]
mod staff_tests;
pub mod stage;
#[cfg(test)]
mod tests;
mod walker;
mod weapon;
mod world;

pub use choice::{Choices, Decor, Light, Mode, Scenery};
pub use facts::{Helper, Room, Who, Worker};
pub use review::Review;
pub use stage::{stage, StageMsg, View};
