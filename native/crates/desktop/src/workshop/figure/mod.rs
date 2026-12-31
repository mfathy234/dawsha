//! People made in code: rings of points along a skeleton, smooth normals, two joints for each point, and the poses
//! they take. `body` builds one, `pose` moves it and `cast` says who looks how.

mod arms;
pub mod body;
mod calc;
pub mod cast;
mod clothes;
mod eyes;
mod fit;
mod hair;
mod head;
mod limbs;
mod logo;
pub mod mesh;
mod paint;
pub mod pose;
mod poses;
mod style;
#[cfg(test)]
mod tests;
pub mod turn;
mod wear;
