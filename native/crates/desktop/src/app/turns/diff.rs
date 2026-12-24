//! One file's diff on a reply card, read from the reply's checkpoint.

use super::*;

/// A file's diff as read from its checkpoint.
#[derive(Debug, Clone)]
pub struct DiffRead {
    text: String,
    mtime_ms: Option<f64>,
}

pub(super) fn read_diff(app: &mut App, key: CardKey, path: String) -> Task<Msg> {
    let (Some(folder), Some(id)) = (folder_of(app, key.0), agent_id(app, key.0)) else {
        card(app, &key).diffs.insert(
            path,
            Diff::Failed("This reply has no snapshot to compare with.".into()),
        );
        return Task::none();
    };
    let entry = card(app, &key);
    if !matches!(entry.diffs.get(&path), Some(Diff::Ready { .. })) {
        entry.diffs.insert(path.clone(), Diff::Loading);
    }
    let file = path.clone();
    let reference = checkpoint_ref(&id, &checkpoint_key(&key.1));
    crate::work::perform(
        async move {
            if !is_local(Path::new(&file)) {
                return Err("Network and device paths are not read.".to_string());
            }
            let reference = reference.ok_or("This reply has no snapshot to compare with.")?;
            dawsha_turns::files::turn_file_diff(&folder, &id, &reference, &file)
                .map(|diff| DiffRead {
                    text: diff.text,
                    mtime_ms: diff.mtime_ms,
                })
                .map_err(|error| {
                    if error == "Checkpoint no longer exists." {
                        "This reply has no snapshot to compare with.".to_string()
                    } else {
                        error
                    }
                })
        },
        move |result| msg(TurnMsg::DiffRead(key.clone(), path.clone(), result)),
    )
}

pub(super) fn edited_since(mtime_ms: Option<f64>, replied_at: Option<i64>) -> bool {
    // Milliseconds since 1970 fit a float exactly.
    match (
        mtime_ms,
        replied_at.and_then(|at| at.to_string().parse::<f64>().ok()),
    ) {
        (Some(saved), Some(replied)) => saved > replied + EDIT_SLACK_MS,
        _ => false,
    }
}

pub(super) fn diff_read(
    app: &mut App,
    key: CardKey,
    path: String,
    result: Result<DiffRead, String>,
) {
    let replied = app.turns.summary(&key).and_then(|s| s.replied_at);
    let entry = card(app, &key);
    if !entry.open.contains(&path) {
        return;
    }
    let open = matches!(entry.diffs.get(&path), Some(Diff::Ready { open: true, .. }));
    let diff = match result {
        Ok(read) => Diff::Ready {
            rows: diff_rows(&read.text),
            changed_since: edited_since(read.mtime_ms, replied),
            open,
        },
        Err(error) => Diff::Failed(error),
    };
    entry.diffs.insert(path, diff);
}
