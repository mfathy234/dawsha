//! Makes a local model ready: Codex's own instructions take about 11,000 tokens, so a small window cannot work.

use crate::args::valid_id;
use crate::run::{self, Failure};
use crate::{address, http, servers, Local, Model, Program, Search, Server, Tool};
use serde_json::json;
use std::time::Duration;

/// The smallest context window a local model can be used with.
pub const MIN_WINDOW: u32 = 32_768;
/// Seconds without a question before LM Studio frees the graphics card again.
const IDLE: &str = "1800";
const LOAD_LIMIT: Duration = Duration::from_secs(120);
const TOO_SMALL: &str =
    "This model is too small for this: its largest context is under 32768 tokens.";

/// Loads the model if needed and returns the window it has; put it in `Local::loaded` before `start_args`. Blocking.
/// No other model is unloaded.
pub fn prepare(model: &Model, search: &Search) -> Result<u32, String> {
    let local = model
        .local
        .as_ref()
        .filter(|_| valid_id(&model.id))
        .ok_or("This is not a local model Dawsha can start.")?;
    if address::local_address(&local.address).as_deref() != Ok(local.address.as_str()) {
        return Err(if cfg!(target_os = "macos") {
            "The model server's address is not on this Mac."
        } else {
            "The model server's address is not on this PC."
        }
        .into());
    }
    if local.largest.is_some_and(|largest| largest < MIN_WINDOW) {
        return Err(TOO_SMALL.into());
    }
    match local.server {
        Server::LmStudio => lm_studio(model, local, search),
        Server::Ollama => ollama(model, local),
    }
}

/// The model as LM Studio has it now.
fn current(model: &Model, local: &Local) -> Result<Local, String> {
    let gone = || "LM Studio is not running, or no longer has this model.".to_string();
    let json = http::get(&format!("{}/api/v0/models", local.address)).map_err(|_| gone())?;
    servers::lm_studio(&json, &local.address)
        .and_then(|models| models.into_iter().find(|m| m.id == model.id))
        .and_then(|m| m.local)
        .ok_or_else(gone)
}

fn lms(program: &Program, args: &[&str], search: &Search) -> Result<(), String> {
    run::output(program, args, &search.home, LOAD_LIMIT, 1024 * 1024)
        .map(|_| ())
        .map_err(|failure| match failure {
            Failure::Late => "LM Studio took too long to load the model.".into(),
            Failure::Failed => {
                "LM Studio could not load the model. There may not be enough memory for it.".into()
            }
        })
}

fn lm_studio(model: &Model, local: &Local, search: &Search) -> Result<u32, String> {
    let now = current(model, local)?;
    if now.largest.is_some_and(|largest| largest < MIN_WINDOW) {
        return Err(TOO_SMALL.into());
    }
    if let Some(window) = now.loaded.filter(|window| *window >= MIN_WINDOW) {
        return Ok(window);
    }
    let program = (search.locate)(Tool::Lms).ok_or(
        "LM Studio's lms tool was not found. Load the model in LM Studio with a context of 32768.",
    )?;
    if now.loaded.is_some() {
        lms(&program, &["unload", &model.id], search)?;
    }
    let window = MIN_WINDOW.to_string();
    let load = [
        "load",
        model.id.as_str(),
        "-c",
        window.as_str(),
        "--ttl",
        IDLE,
        "-y",
    ];
    lms(&program, &load, search)?;
    match current(model, local)?.loaded {
        Some(window) if window >= MIN_WINDOW => Ok(window),
        _ => Err("LM Studio did not load the model with a context of 32768.".into()),
    }
}

/// Codex cannot ask Ollama for a window, so the model is loaded with Ollama's own setting and that is checked.
fn ollama(model: &Model, local: &Local) -> Result<u32, String> {
    let gone = |_| "Ollama is not running, or no longer has this model.".to_string();
    let show = servers::ollama_show(&local.address, &model.id).map_err(gone)?;
    if servers::ollama_largest(&show).is_some_and(|largest| largest < MIN_WINDOW) {
        return Err(TOO_SMALL.into());
    }
    http::post(
        &format!("{}/api/generate", local.address),
        &json!({ "model": model.id, "stream": false }),
        LOAD_LIMIT,
    )
    .map_err(|_| "Ollama could not load the model.".to_string())?;
    let ps = http::get(&format!("{}/api/ps", local.address)).map_err(gone)?;
    judge(servers::ollama_loaded(&ps, &model.id))
}

pub(crate) fn judge(window: Option<u32>) -> Result<u32, String> {
    match window {
        Some(window) if window >= MIN_WINDOW => Ok(window),
        Some(window) => Err(format!(
            "Ollama runs this model with a context of {window} tokens. Set the context length to 32768 or more in Ollama's settings, then try again."
        )),
        None => Err("Ollama does not say how large this model's context is. Update Ollama, then try again.".into()),
    }
}
