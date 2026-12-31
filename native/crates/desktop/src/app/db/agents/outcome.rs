//! What became of a statement an agent put in the pane, once it ran.

use super::{answer, read, reply_to_agent, DbAgents};
use crate::app::db::{DbOp, DbPayload};
use crate::app::App;

use super::place::{describe, State};

/// The statement without what running it through the editor drops.
fn normal(sql: &str) -> String {
    let text = sql.replace("\r\n", "\n");
    text.trim()
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace())
        .to_string()
}

impl DbAgents {
    fn awaiting(&self, doc: u64, op: &DbOp) -> Option<usize> {
        self.watches.iter().position(|watch| {
            watch.doc == doc
                && matches!(
                    (op, &watch.state),
                    (DbOp::AgentRead { .. }, State::Running)
                        | (DbOp::Query { .. }, State::Written | State::Waiting { .. })
                )
        })
    }
}

/// Records what a statement an agent put in the pane came to. `said_by_database` is true when the error is about the
/// statement, not about reaching the server. What the person changed before running it is not the agent's to read.
pub(in crate::app::db) fn ran(
    app: &mut App,
    doc: u64,
    op: &DbOp,
    outcome: &Result<DbPayload, String>,
    said_by_database: bool,
) {
    let Some(at) = app.db.agents.awaiting(doc, op) else {
        return;
    };
    let watch = &app.db.agents.watches[at];
    let changed = matches!(op, DbOp::Query { sql, .. } if normal(sql) != normal(&watch.wrote));
    let state = match outcome {
        _ if changed => State::Changed,
        Ok(DbPayload::Query(result, ..)) => State::Done(answer::rows(result)),
        Err(error) if said_by_database => {
            let mut hidden = read::secrets(&watch.connection.id);
            hidden.extend(watch.connection.hidden.iter().cloned());
            State::Failed(answer::refusal(error, &hidden))
        }
        _ => State::Failed(
            "The statement did not run. The person sees why in the database pane.".into(),
        ),
    };
    let watch = &mut app.db.agents.watches[at];
    watch.state = state;
    let reply = watch.reply.take();
    let told = describe(watch);
    app.db.agents.revision += 1;
    reply_to_agent(app, reply, Ok(told));
}
