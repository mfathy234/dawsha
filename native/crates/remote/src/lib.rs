//! Pairing and authorization primitives for the native remote access server.

mod auth;
mod server;

pub use auth::{
    Capabilities, Device, DeviceRepository, PairedDevice, PairingCode, RemoteAuth, SecretStore,
};
pub use server::{RemoteServer, RemoteState};
