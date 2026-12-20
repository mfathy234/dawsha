//! The work behind the Skills tab: scanning installed skills and agents, installing and removing the Dawsha skill, and
//! exporting. Each call takes the locations it needs, so the window can run it on a background task.

use dawsha_skills::{
    export_skill, export_skills, install_skill, list_skills, remove_installed_skill, skill_status,
    BulkSkillExport, SkillEntry, SkillHomes, SkillLocations, SkillStatus,
};
use std::path::{Path, PathBuf};

/// The sentence shown when the home folder cannot be found.
const NO_HOME: &str = "Could not find your home folder.";
/// The sentence shown when the Dawsha skill change fails without saying why.
const SKILL_CHANGE_FAILED: &str = "The Dawsha skill could not be changed.";

/// Where the skills live: the folders the inventory scans, and the agent homes the Dawsha skill is written to.
#[derive(Clone, Debug)]
pub struct SkillsLocations {
    /// The folders the inventory scans.
    pub locations: SkillLocations,
    /// The agent homes the Dawsha skill is installed in.
    pub homes: SkillHomes,
}

/// What a scan or a Dawsha skill change leaves behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillsUpdate {
    /// Every installed skill and agent, in the inventory's order.
    pub entries: Vec<SkillEntry>,
    /// The Dawsha skill's state for each agent.
    pub status: SkillStatus,
}

/// A change to the Dawsha skill for Claude and Codex.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillOp {
    /// Write the current Dawsha skill for both agents.
    Install,
    /// Delete the Dawsha skill from both agents.
    Remove,
}

/// What an export wrote: one item into the chosen folder, or a selection into a `dawsha-export` folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillExport {
    /// One skill or agent, copied into the chosen folder.
    One(PathBuf),
    /// The selection, with the items that could not be exported.
    Many(BulkSkillExport),
}

fn scan_locations(loc: &SkillsLocations, projects: &[PathBuf]) -> SkillLocations {
    SkillLocations {
        projects: projects.to_vec(),
        ..loc.locations.clone()
    }
}

fn required(locations: Option<&SkillsLocations>) -> Result<&SkillsLocations, String> {
    locations.ok_or_else(|| NO_HOME.to_string())
}

/// Scans the installed skills and agents and reads the Dawsha skill's state.
pub fn load_skills(
    locations: Option<&SkillsLocations>,
    projects: &[PathBuf],
) -> Result<SkillsUpdate, String> {
    let loc = required(locations)?;
    Ok(SkillsUpdate {
        entries: list_skills(&scan_locations(loc, projects)),
        status: skill_status(&loc.homes),
    })
}

/// Installs or removes the Dawsha skill for both agents, then scans again.
pub fn change_dawsha_skill(
    locations: Option<&SkillsLocations>,
    op: &SkillOp,
    projects: &[PathBuf],
) -> Result<SkillsUpdate, String> {
    let loc = required(locations)?;
    let change = match op {
        SkillOp::Install => install_skill(&loc.homes, &[]),
        SkillOp::Remove => remove_installed_skill(&loc.homes, &[]),
    };
    if !change.ok {
        return Err(change
            .error
            .unwrap_or_else(|| SKILL_CHANGE_FAILED.to_string()));
    }
    load_skills(locations, projects)
}

/// Copies one installed skill or agent into an existing folder.
pub fn export_one(
    locations: Option<&SkillsLocations>,
    id: &str,
    folder: &Path,
    projects: &[PathBuf],
) -> Result<PathBuf, String> {
    let loc = required(locations)?;
    export_skill(&scan_locations(loc, projects), id, folder)
}

/// Exports a selection into a `dawsha-export` folder inside `folder`.
pub fn export_many(
    locations: Option<&SkillsLocations>,
    ids: &[String],
    folder: &Path,
    projects: &[PathBuf],
) -> Result<BulkSkillExport, String> {
    let loc = required(locations)?;
    export_skills(&scan_locations(loc, projects), ids, folder)
}
