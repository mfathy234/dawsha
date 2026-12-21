//! Finds, runs and reads the tests of a project (dotnet, vitest, jest, pytest) and tracks their coverage.

pub mod coverage;
pub mod detect;
pub mod exec;
pub mod lane;
pub mod model;
pub mod parse_common;
pub mod parse_dotnet;
pub mod parse_js;
pub mod parse_python;
pub mod parse_trx;
pub mod pattern;
pub mod plan;
pub mod python;
pub mod safety;
pub mod scan;
pub mod selection;
pub mod service;
mod service_discover;
mod service_run;
pub mod system_exec;
