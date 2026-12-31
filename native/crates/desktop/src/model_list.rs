//! The one list of models a chat picks from, and what a chat keeps about the model it is on.

use crate::chat::ChatAttachment;
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_models::{Maker, Model};
use std::time::{Duration, Instant};

pub use dawsha_models::Catalog;

/// How long an agent may take to show its box before the message comes back.
pub const START_WAIT: Duration = Duration::from_secs(60);
/// What stands before the person's own message in the prompt that hands a chat over.
pub const MESSAGE_MARK: &str = "[Dawsha message]";

/// The models that can be used now. Slow once it asks the agents and local servers, so never on the window's thread.
pub fn read_catalog(addresses: &dawsha_models::Addresses) -> Catalog {
    dawsha_models::catalog::read(&search(), addresses)
}

fn search() -> dawsha_models::Search<'static> {
    dawsha_models::Search {
        home: crate::model_search::home(),
        locate: &crate::model_search::locate,
    }
}

/// Loads a local model before its agent starts and gives the context window it got. Takes seconds to minutes.
pub fn prepare_local(model: &Model) -> Result<u32, String> {
    dawsha_models::local::prepare(model, &search())
}

/// The list used until the catalog is read.
pub fn fixed() -> Catalog {
    Catalog {
        models: dawsha_models::claude(),
        problems: Vec::new(),
    }
}

#[derive(Debug, Default)]
pub struct ModelList {
    pub catalog: Option<Catalog>,
    pub loading: bool,
}

impl ModelList {
    /// The list as it is now; the fixed one while nothing was read.
    pub fn now(&self) -> Catalog {
        self.catalog.clone().unwrap_or_else(fixed)
    }
}

/// The model picked for a chat, used from its next message on. An empty id means "as that agent is set".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub model: Model,
    pub effort: Option<String>,
}

/// A message on its way to a model that is not answering yet. It is held here and nowhere else until it is typed.
#[derive(Debug, Clone)]
pub struct Outgoing {
    pub to: Choice,
    /// Asked with "@": the next message goes back to the chosen model.
    pub once: bool,
    /// What is typed into the agent.
    pub text: String,
    /// What goes back into the box when it cannot be sent.
    pub draft: String,
    pub attachments: Vec<ChatAttachment>,
    /// The last message again, after a limit: the thread already shows it.
    pub resend: bool,
    /// The local model is loaded.
    pub prepared: bool,
    /// The agent that answers goes on with the model it has, so nothing is said about it.
    pub same: bool,
    pub stage: Stage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// An agent of the chat is still working.
    Waiting,
    /// A local model is being loaded.
    Loading,
    /// The agent is being started or made ready; None until its session is known.
    Starting {
        session: Option<SessionId>,
        since: Instant,
    },
    /// Its log is being read, or the handover written.
    Handing(SessionId),
}

/// The open picker.
#[derive(Debug, Clone, Default)]
pub struct Picker {
    pub query: String,
    pub selected: usize,
}

pub fn maker_of(kind: Kind, local: bool) -> Maker {
    match kind {
        Kind::Codex if local => Maker::Local,
        Kind::Codex => Maker::Codex,
        Kind::Antigravity => Maker::Antigravity,
        Kind::Claude | Kind::Shell => Maker::Claude,
    }
}

pub fn kind_of(maker: Maker) -> Kind {
    match maker {
        Maker::Claude => Kind::Claude,
        Maker::Codex | Maker::Local => Kind::Codex,
        Maker::Antigravity => Kind::Antigravity,
    }
}

pub fn maker_name(maker: Maker) -> &'static str {
    match maker {
        Maker::Claude => "Claude",
        Maker::Codex => "Codex",
        Maker::Antigravity => "Antigravity",
        Maker::Local => crate::system_words::on("On this PC", "On this Mac"),
    }
}

/// A reply's heading: "Claude Opus 5.6", "Codex Astra", "Gemma 4 12B".
pub fn full_name(model: &Model) -> String {
    let maker = match model.maker {
        Maker::Local => return model.name.clone(),
        maker => maker_name(maker),
    };
    if model.name.is_empty() {
        maker.to_string()
    } else if model.name.starts_with(maker) {
        model.name.clone()
    } else {
        format!("{maker} {}", model.name)
    }
}

/// The short name on the picker's button and in sentences.
pub fn short_name(model: &Model) -> String {
    if model.name.is_empty() {
        maker_name(model.maker).to_string()
    } else {
        model.name.clone()
    }
}

/// A model that stands for an agent as it is set, when nothing says which one it runs.
pub fn as_set(maker: Maker) -> Model {
    Model {
        maker,
        id: String::new(),
        name: String::new(),
        hint: String::new(),
        efforts: Vec::new(),
        local: None,
    }
}

/// Whether an agent set to `has` must be told to use `wanted`; one that is unknown must.
pub fn must_change(wanted: &Model, has: &Model) -> bool {
    wanted.maker != has.maker || (!wanted.id.is_empty() && wanted.id != has.id)
}

/// Whether two picks name the same model; an unnamed one matches any model of its maker.
pub fn same_model(a: &Model, b: &Model) -> bool {
    a.maker == b.maker && (a.id.is_empty() || b.id.is_empty() || a.id == b.id)
}

/// The word that names a model after "@": its first word for the first model that has it, which is the newest.
pub fn handle(model: &Model, all: &[Model]) -> String {
    let first = |name: &str| name.split_whitespace().next().unwrap_or("").to_string();
    let word = first(&model.name);
    let holder = all
        .iter()
        .find(|other| first(&other.name).eq_ignore_ascii_case(&word));
    if holder.is_some_and(|holder| holder.maker == model.maker && holder.id == model.id) {
        word
    } else {
        model.name.split_whitespace().collect::<Vec<_>>().join("-")
    }
}

/// The model a message names with "@", if it names one.
pub fn asked_once(text: &str, all: &[Model]) -> Option<Model> {
    text.split_whitespace()
        .filter_map(|word| word.strip_prefix('@'))
        .find_map(|word| {
            let word = word.trim_end_matches([',', '.', ':', '?', '!']);
            all.iter()
                .find(|model| handle(model, all).eq_ignore_ascii_case(word))
                .cloned()
        })
}

/// The models the search keeps, grouped by maker in the list's order.
pub fn shown(catalog: &Catalog, query: &str) -> Vec<Model> {
    let needle = query.trim().to_lowercase();
    let mut models: Vec<Model> = catalog
        .models
        .iter()
        .filter(|model| {
            needle.is_empty()
                || format!("{} {} {}", maker_name(model.maker), model.name, model.hint)
                    .to_lowercase()
                    .contains(&needle)
        })
        .cloned()
        .collect();
    models.sort_by_key(|model| model.maker);
    models
}
