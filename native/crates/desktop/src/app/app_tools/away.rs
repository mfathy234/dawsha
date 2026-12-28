//! What happened in the caller's project while the person was away.

use super::{Answer, Caller};
use crate::app::App;
use dawsha_cli::Reply;

use std::sync::mpsc::Sender;

pub(super) fn request(_app: &mut App, _caller: &Caller, _reply: &Sender<Reply>) -> Answer {
    Answer::Now(Err("Not ready yet.".into()))
}
