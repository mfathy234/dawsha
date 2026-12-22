//! Cheap per-project session file stamps used to refresh only projects whose session files changed.

use crate::candidates::gather;
use crate::model::{Project, ResumeQuery, SessionHomes};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Collects a stamp for each project's session candidate files without reading transcript contents.
pub fn folder_stamps(projects: &[Project], homes: &SessionHomes) -> HashMap<String, u64> {
    let mut stamps = HashMap::new();
    for project in projects {
        let gathered = gather(
            std::slice::from_ref(project),
            &ResumeQuery::default(),
            homes,
            None,
        );
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for candidate in gathered.candidates {
            candidate.path.hash(&mut hasher);
            candidate.modified_at.hash(&mut hasher);
            candidate.size.hash(&mut hasher);
        }
        stamps.insert(project.id.clone(), hasher.finish());
    }
    stamps
}

/// Returns IDs whose current session file stamp differs from the previous check.
pub fn changed_projects(
    previous: &HashMap<String, u64>,
    current: &HashMap<String, u64>,
) -> Vec<String> {
    current
        .iter()
        .filter(|(id, stamp)| previous.get(*id) != Some(*stamp))
        .map(|(id, _)| id.clone())
        .collect()
}
