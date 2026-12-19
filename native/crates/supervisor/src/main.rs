//! The session supervisor process started by the Dawsha Native window.
#![windows_subsystem = "windows"]

use dawsha_supervisor::paths::{new_credential, pipe_name};
use dawsha_supervisor::server::serve;
use std::time::Duration;

fn main() -> std::io::Result<()> {
    let credential = new_credential()?;
    serve(&pipe_name(), credential, Duration::from_secs(30))
}
