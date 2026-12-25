//! Short facts about a project that every agent session shares. The facts are data and never instructions: agents only
//! propose, the person keeps, and nothing an agent does deletes or rewrites a fact.

pub mod doubt;
pub mod guard;
mod model;
pub mod place;
mod propose;
mod review;
mod search;
pub mod start;
mod store;

pub use model::*;
pub use propose::{Mark, Saved};
pub use search::{Found, Hit, Query, Reader};
pub use store::{Entry, Store};
