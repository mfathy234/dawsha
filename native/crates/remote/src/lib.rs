//! Pairing, authorization, prompt safety and the loopback server for native remote access.

mod api;
mod api_control;
pub mod approvals;
mod auth;
pub mod guard;
mod mailbox;
pub mod prompt_card;
mod runs;
mod server;
mod state;
mod streams;

pub use auth::{
    Capabilities, Device, DeviceRepository, PairedDevice, PairingCode, Permissions, RemoteAuth,
    SecretStore,
};
pub use mailbox::{Envelope, Mailbox, NO_ANSWER};
pub use server::RemoteServer;
pub use state::{Activity, RemoteState, TerminalScreen, GONE_SESSION, GONE_TERMINAL};
