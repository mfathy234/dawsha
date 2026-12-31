//! The models a chat can use: what each installed agent offers and what the local model servers hold, and how an agent is
//! started on one of them.

mod address;
mod agents;
mod args;
pub mod catalog;
mod http;
pub mod local;
mod run;
mod servers;

pub use address::{local_address, Addresses};
pub use agents::claude;
pub use args::valid_id;
pub use run::{Program, Search, Tool};
pub use servers::{ask, Reply};

/// Who a model belongs to, in the order the list shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Maker {
    Claude,
    Codex,
    Antigravity,
    /// On this PC. The Codex CLI runs these, so they can read and change files.
    Local,
}

/// A program that serves local models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Server {
    LmStudio,
    Ollama,
}

/// Where a local model is served.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Local {
    pub server: Server,
    /// Such as `http://127.0.0.1:1234`, without a path. Always this PC.
    pub address: String,
    /// The context window it is loaded with, when it is loaded.
    pub loaded: Option<u32>,
    /// The largest context window it can have.
    pub largest: Option<u32>,
}

/// One model of the list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Model {
    pub maker: Maker,
    /// What the agent takes after `--model`.
    pub id: String,
    pub name: String,
    /// A few words on what it is for; empty when nothing is known.
    pub hint: String,
    /// The effort levels it takes, lowest first; empty when it takes none.
    pub efforts: Vec<String>,
    pub local: Option<Local>,
}

/// Every model that can be used now, and why a maker has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<Model>,
    pub problems: Vec<(Maker, String)>,
}

/// The arguments that start `model`'s agent on it, before any other: a new session, or `resume` with a conversation id.
pub fn start_args(model: &Model, effort: Option<&str>, resume: Option<&str>) -> Vec<String> {
    args::build(model, effort, resume)
}

#[cfg(test)]
mod tests;
