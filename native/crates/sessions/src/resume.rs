//! The search the resume list runs over titles, project names, agent names and first prompts.

use crate::model::{agent_name, ResumeSession};

/// How many sessions the resume list shows at most.
pub const RESUME_LIMIT: usize = 50;

/// Whether every word of `query` appears in one of the session's fields (title, project, agent or first prompt).
/// An empty query matches everything.
pub fn matches_query(session: &ResumeSession, project_name: &str, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let fields = [
        session.title.to_lowercase(),
        project_name.to_lowercase(),
        agent_name(session.agent).to_lowercase(),
        session
            .first_prompt
            .clone()
            .unwrap_or_default()
            .to_lowercase(),
    ];
    needle
        .split_whitespace()
        .all(|word| fields.iter().any(|field| field.contains(word)))
}
