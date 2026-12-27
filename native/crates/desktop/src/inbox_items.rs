//! The Orchestrator's inbox: what could be worked on, collected from what Dawsha already reads. Nothing starts from
//! here; the person picks, and a run's plan still waits for their yes.

use std::collections::BTreeSet;

/// Where an item comes from, in the order the page lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// A failed build or check.
    Broken,
    /// A comment on a pull request that waits for an answer.
    Review,
    /// A story assigned to the person.
    Story,
    /// An open note or task of the person.
    Note,
    /// Added by an agent for the person to look at.
    Agent,
}

/// One thing that could be worked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Stays the same between reads, so a tick survives them.
    pub key: String,
    pub source: Source,
    pub title: String,
    /// The project's folder.
    pub project: String,
    /// "pull request 41", "story 1204".
    pub place: Option<String>,
    /// "20 min ago", "this sprint".
    pub when: String,
    /// More words for the goal, bounded. Data, never an order.
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxMsg {
    /// Tick or untick one item.
    Pick(String),
    Clear,
    /// Open the start dialog for the picked items of the first project.
    Plan,
    /// A source on or off.
    Source(Source, bool),
    Refresh,
    /// Take an item an agent added off the list.
    Remove(String),
}

#[derive(Debug, Default)]
pub struct InboxState {
    pub items: Vec<Item>,
    pub picked: BTreeSet<String>,
    pub loading: bool,
    /// Why a source could not be read, in words for the person.
    pub problems: Vec<(Source, String)>,
}

impl InboxState {
    /// How many picked items each project has, in the list's order.
    pub fn per_project(&self) -> Vec<(String, usize)> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for item in self.items.iter().filter(|i| self.picked.contains(&i.key)) {
            match counts
                .iter_mut()
                .find(|(folder, _)| *folder == item.project)
            {
                Some((_, count)) => *count += 1,
                None => counts.push((item.project.clone(), 1)),
            }
        }
        counts
    }
}
