//! What the local model servers hold.

use crate::agents::{local_name, words};
use crate::args::valid_id;
use crate::http::{self, Failure};
use crate::{address, Local, Maker, Model, Server};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const MOST_MODELS: usize = 100;
/// How long Ollama's models are asked about one by one before the rest are judged by their tags.
const DETAILS: Duration = Duration::from_secs(4);

/// What a server said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Running(Vec<Model>),
    NotRunning,
    Failed(String),
}

fn label(server: Server) -> &'static str {
    match server {
        Server::LmStudio => "LM Studio",
        Server::Ollama => "Ollama",
    }
}

/// Asks one server for its models; an empty address means its usual one.
pub fn ask(server: Server, address: &str) -> Reply {
    let address = match address::resolve(server, address) {
        Ok(address) => address,
        Err(why) => return Reply::Failed(format!("{}: {why}", label(server))),
    };
    let found = match server {
        Server::LmStudio => http::get(&format!("{address}/api/v0/models"))
            .and_then(|json| lm_studio(&json, &address).ok_or(Failure::Unreadable)),
        Server::Ollama => ollama(&address),
    };
    match found {
        Ok(models) => Reply::Running(models),
        Err(Failure::Unreachable) => Reply::NotRunning,
        Err(Failure::Unreadable) => Reply::Failed(format!(
            "{}'s list of models could not be read.",
            label(server)
        )),
    }
}

fn model(server: Server, address: &str, id: &str) -> Model {
    Model {
        maker: Maker::Local,
        id: id.to_string(),
        name: words(&local_name(id)),
        hint: label(server).to_string(),
        efforts: Vec::new(),
        local: Some(Local {
            server,
            address: address.to_string(),
            loaded: None,
            largest: None,
        }),
    }
}

fn number(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// `GET /api/v0/models`, without the embedding models.
pub(crate) fn lm_studio(json: &Value, address: &str) -> Option<Vec<Model>> {
    let entries = json.get("data")?.as_array()?;
    let found = entries
        .iter()
        .filter(|entry| matches!(entry["type"].as_str(), Some("llm" | "vlm")))
        .filter_map(|entry| {
            let id = entry["id"].as_str().filter(|id| valid_id(id))?;
            let mut found = model(Server::LmStudio, address, id);
            if let Some(local) = &mut found.local {
                if entry["state"] == "loaded" {
                    local.loaded = number(&entry["loaded_context_length"]);
                }
                local.largest = number(&entry["max_context_length"]);
            }
            Some(found)
        })
        .take(MOST_MODELS)
        .collect();
    Some(found)
}

/// Whether a model only makes embeddings: what `/api/show` says, else what its name and family suggest.
fn embeds(tag: &Value, show: Option<&Value>) -> bool {
    if let Some(capabilities) = show.and_then(|s| s["capabilities"].as_array()) {
        return !capabilities.iter().any(|c| c == "completion");
    }
    let family = tag["details"]["family"].as_str().unwrap_or_default();
    let name = tag["name"].as_str().unwrap_or_default();
    family.contains("bert") || name.contains("embed")
}

/// The largest window `/api/show` reports, under a key that starts with the architecture.
pub(crate) fn ollama_largest(show: &Value) -> Option<u32> {
    show["model_info"]
        .as_object()?
        .iter()
        .find(|(key, _)| key.ends_with(".context_length"))
        .and_then(|(_, value)| number(value))
}

/// The window `/api/ps` reports for a loaded model.
pub(crate) fn ollama_loaded(ps: &Value, id: &str) -> Option<u32> {
    ps["models"]
        .as_array()?
        .iter()
        .find(|entry| entry["name"] == id || entry["model"] == id)
        .and_then(|entry| number(&entry["context_length"]))
}

/// The models of `GET /api/tags`; `show` gives `/api/show` of one, when there is time to ask.
pub(crate) fn ollama_models(
    tags: &Value,
    ps: &Value,
    address: &str,
    mut show: impl FnMut(&str) -> Option<Value>,
) -> Option<Vec<Model>> {
    let entries = tags.get("models")?.as_array()?;
    let found = entries
        .iter()
        .take(MOST_MODELS)
        .filter_map(|tag| {
            let id = tag["name"].as_str().filter(|id| valid_id(id))?;
            let details = show(id);
            if embeds(tag, details.as_ref()) {
                return None;
            }
            let mut found = model(Server::Ollama, address, id);
            if let Some(local) = &mut found.local {
                local.loaded = ollama_loaded(ps, id);
                local.largest = details.as_ref().and_then(ollama_largest);
            }
            Some(found)
        })
        .collect();
    Some(found)
}

pub(crate) fn ollama_show(address: &str, id: &str) -> Result<Value, Failure> {
    http::post(
        &format!("{address}/api/show"),
        &json!({ "model": id }),
        http::QUICK,
    )
}

fn ollama(address: &str) -> Result<Vec<Model>, Failure> {
    let started = Instant::now();
    let tags = http::get(&format!("{address}/api/tags"))?;
    let ps = http::get(&format!("{address}/api/ps")).unwrap_or_default();
    ollama_models(&tags, &ps, address, |id| {
        (started.elapsed() < DETAILS)
            .then(|| ollama_show(address, id).ok())
            .flatten()
    })
    .ok_or(Failure::Unreadable)
}
