//! Where the next release of the caller's project stands, and a draft of its notes for the person.

use super::{Answer, Caller};
use crate::app::App;
use dawsha_cli::Reply;
use serde_json::Value;
use std::sync::mpsc::Sender;

pub(super) fn request(
    _app: &mut App,
    _caller: &Caller,
    _tool: &str,
    _input: &Value,
    _reply: &Sender<Reply>,
) -> Answer {
    Answer::Now(Err("Not ready yet.".into()))
}
