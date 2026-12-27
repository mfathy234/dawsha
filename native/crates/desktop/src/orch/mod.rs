//! The Orchestrator's screens: what they show and what a press asks for. Nothing here starts or runs anything.

pub mod example;
pub mod line;
pub mod night;
pub mod phone;
pub mod pull_request;
pub mod review;
pub mod screen;
pub mod words;

pub use screen::{Confirm, Extra, Msg as OrchUiMsg, Pick, Pr, Screen, SetupForm, Slot};

/// The goal in the start dialog.
pub const GOAL_ID: &str = "orchestrator-goal";
/// The message box of the Orchestrator's page.
pub const COMPOSER_ID: &str = "orchestrator-message";
/// The field of the person's own answer.
pub const ANSWER_ID: &str = "orchestrator-answer";
