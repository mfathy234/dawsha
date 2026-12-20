//! Dawsha Missions: plans that split work into tasks, a transactional store, the dispatch engine, the task runner, the verification gate and merge-back.

pub mod agent_bridge;
pub mod dispatch;
pub mod drafts;
pub mod engine;
pub mod git;
pub mod import;
pub mod inventory;
pub mod limits;
pub mod merge;
pub mod model;
pub mod paths;
pub mod planning;
pub mod provider;
pub mod quota;
pub mod runner;
pub mod state;
pub mod store;
pub mod verify;
pub mod view;
pub mod workers;
pub mod workspace;

pub use dispatch::Outcome;
pub use model::{
    allowed_path, impacted, overlaps, valid_verify_command, validate_plan, Autonomy, MissionTask,
    Plan, VerifyStatus, Worker, AGENTS,
};
pub use state::{Claim, Mission, MissionStatus, Phase, Progress, TaskState};
pub use store::MissionStore;
