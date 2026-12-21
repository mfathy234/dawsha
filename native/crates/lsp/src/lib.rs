//! The language server host behind the Files editor and code navigation: JSON-RPC over stdio with framing, server providers and project paths, document sync, LSP queries, and the navigation answers built on them.

pub mod capabilities;
pub mod csharp;
pub mod executables;
pub mod framing;
pub mod host;
pub mod host_incoming;
pub mod host_start;
pub mod host_state;
pub mod launch;
pub mod limits;
pub mod nav_client;
pub mod nav_extras;
pub mod rpc;
pub mod servers;
pub mod service;
pub mod service_routes;
pub mod spec;
pub mod stale_callers;
pub mod text;
pub mod types;
pub mod workspace_typescript;
