//! Numbers a database request, marks who is waiting for it and starts it off the window's thread.

use super::operations::{perform, Job};
use super::{DbMsg, DbOp, DbResult, Tag};
use crate::app::{App, Msg};
use iced::Task;

/// Reads the saved connections.
pub(crate) fn load(app: &mut App) -> Task<Msg> {
    send(app, DbOp::Load, None)
}

fn project_root(app: &App) -> Option<std::path::PathBuf> {
    app.panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| std::path::PathBuf::from(&launch.cwd))
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| app.settings.folder.as_deref().map(std::path::PathBuf::from))
}

fn job(app: &mut App, op: DbOp, doc: Option<u64>) -> Job {
    let request = app.db.next_request();
    let own = doc.and_then(|id| app.db.docs.iter().find(|d| d.id == id));
    let connection = own.map_or_else(|| app.db.selected.clone(), |d| d.connection.clone());
    let connection = match &op {
        DbOp::Listing { connection } => connection.clone(),
        _ => connection,
    };
    let catalog = own.map_or_else(|| app.db.selected_database.clone(), |d| d.catalog.clone());
    match &op {
        DbOp::Explore { .. } => {
            app.db.explore_request = request;
            app.db.exploring = true;
            app.db.explorer_error = None;
        }
        DbOp::Catalogs => app.db.explore_request = request,
        DbOp::Test(_) | DbOp::Save(_) | DbOp::Edit => {
            app.db.form_request = request;
            app.db.busy = true;
        }
        DbOp::Preview { .. }
        | DbOp::Query { .. }
        | DbOp::AgentRead { .. }
        | DbOp::Explain { .. }
        | DbOp::Apply { .. } => {
            if let Some(doc) = doc.and_then(|id| app.db.doc_mut(id)) {
                doc.running = Some(request);
                doc.note = None;
            }
        }
        _ => {}
    }
    Job {
        op,
        tag: Tag {
            request,
            connection,
            doc,
        },
        catalog,
        project_root: project_root(app),
    }
}

/// Starts a database request on Iced's worker executor.
pub(super) fn send(app: &mut App, op: DbOp, doc: Option<u64>) -> Task<Msg> {
    let job = job(app, op, doc);
    let lost = DbResult {
        op: job.op.clone(),
        tag: job.tag.clone(),
        outcome: Err("The database worker stopped before the request finished.".into()),
        failed_change: None,
    };
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || perform(job))
                .await
                .unwrap_or(lost)
        },
        |result| Msg::Databases(DbMsg::Finished(Box::new(result))),
    )
}
