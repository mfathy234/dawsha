//! Why a fact may no longer hold. Nothing here is stored: it is worked out from the files and the clock when asked.

use crate::{place, Fact, FileLink, State, AGE_DOUBT};
use std::path::Path;

/// The linked files of a fact that changed since it was confirmed, and whether one is gone.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub changed: Vec<String>,
    pub gone: bool,
}

pub fn files(links: &[FileLink], root: &Path) -> Files {
    let mut seen = Files::default();
    for link in links {
        match place::file_in(root, &link.path) {
            None => seen.gone = true,
            Some((_, full)) => {
                if place::hash(&full).is_some_and(|now| now != link.hash) {
                    seen.changed.push(link.path.clone());
                }
            }
        }
    }
    seen
}

/// The reason to doubt `fact`, in a sentence: what an agent reported, a linked file that is gone, or its age.
pub fn reason(fact: &Fact, files: &Files, now: i64) -> Option<String> {
    if let Some(reported) = &fact.reported {
        return Some(reported.clone());
    }
    if files.gone {
        return Some("A linked file is gone".into());
    }
    let seen = fact.confirmed_at.max(fact.found_at).max(fact.created_at);
    (fact.state == State::Kept && now.saturating_sub(seen) > AGE_DOUBT)
        .then(|| "Not confirmed for 90 days".into())
}

pub fn of(fact: &Fact, root: &Path, now: i64) -> Option<String> {
    reason(fact, &files(&fact.files, root), now)
}
