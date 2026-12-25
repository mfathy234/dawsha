//! What only the person does: keep, edit, decline, remove, restore and undo. Each change is one line of history.

use crate::guard::{self, Mask};
use crate::propose::{links, new_fact};
use crate::store::{all, change, erase, load, optimize, Stamp};
use crate::{Draft, Error, Fact, FileLink, Result, Source, State, Store, KEPT_MAX};
use rusqlite::{params, Connection};
use std::path::Path;

const GONE: &str = "This fact is no longer there.";

fn held(db: &Connection, project: &str, id: i64) -> Result<Fact> {
    load(db, project, id)?.ok_or_else(|| Error::refused(GONE))
}

fn room(db: &Connection, project: &str) -> Result<()> {
    let kept = all(db, project)?
        .iter()
        .filter(|fact| fact.state == State::Kept)
        .count();
    match kept < KEPT_MAX {
        true => Ok(()),
        false => Err(Error::refused(format!(
            "This project holds {KEPT_MAX} facts. Remove some first."
        ))),
    }
}

fn record(
    db: &Connection,
    project: &str,
    before: Option<&Fact>,
    after: &Fact,
    what: &'static str,
    now: i64,
    batch: i64,
) -> Result<(i64, i64)> {
    let you = Source::person();
    let stamp = Stamp {
        who: &you,
        what,
        now,
    };
    Ok(change(db, project, before, after, stamp, batch)?)
}

/// Makes `fact` kept, and the fact it replaces replaced, as one change.
fn settle(
    db: &Connection,
    project: &str,
    before: Option<&Fact>,
    fact: Fact,
    now: i64,
) -> Result<i64> {
    let old = match fact.replaces {
        Some(id) => load(db, project, id)?.filter(|old| old.state == State::Kept),
        None => None,
    };
    if old.is_none() {
        room(db, project)?;
    }
    let next = Fact {
        state: State::Kept,
        confirmed_at: now,
        removed_at: 0,
        // What the person adds or keeps is given to sessions until they untick it.
        pinned: before.is_none_or(|was| was.state == State::Waiting)
            || fact.pinned
            || old.as_ref().is_some_and(|old| old.pinned),
        ..fact
    };
    let what = if before.is_some() { "Kept" } else { "Added" };
    let (id, batch) = record(db, project, before, &next, what, now, 0)?;
    if let Some(old) = old {
        let replaced = Fact {
            state: State::Replaced,
            ..old.clone()
        };
        record(db, project, Some(&old), &replaced, "Replaced", now, batch)?;
    }
    Ok(id)
}

/// The draft's files hashed now; a link the fact already had stays even when its file is gone.
fn edited_files(root: &Path, draft: &Draft, was: &[FileLink]) -> Result<Vec<FileLink>> {
    let mut files = Vec::new();
    for path in &draft.files {
        match links(root, std::slice::from_ref(path)) {
            Ok(made) => files.extend(made),
            Err(error) => files.push(
                was.iter()
                    .find(|link| link.path == *path)
                    .cloned()
                    .ok_or(error)?,
            ),
        }
    }
    Ok(files)
}

fn reworded(fact: &Fact, draft: &Draft, files: Vec<FileLink>) -> Fact {
    Fact {
        kind: draft.kind,
        title: draft.title.clone(),
        body: draft.body.clone(),
        why: draft.why.clone(),
        files,
        runnable: guard::runnable(&format!("{}\n{}\n{}", draft.title, draft.body, draft.why)),
        ..fact.clone()
    }
}

impl Store {
    /// Changes one fact the person named, with a line of history.
    fn adjust(
        &mut self,
        project: &str,
        id: i64,
        what: &'static str,
        now: i64,
        how: impl FnOnce(&Fact) -> Fact,
    ) -> Result<()> {
        self.write(|db| {
            let was = held(db, project, id)?;
            record(db, project, Some(&was), &how(&was), what, now, 0)?;
            Ok(())
        })
    }

    /// A fact the person writes is kept at once; with `replaces` it takes that one's place.
    pub fn add(
        &mut self,
        project: &str,
        root: &Path,
        draft: &Draft,
        mask: &Mask,
        now: i64,
    ) -> Result<i64> {
        let draft = guard::checked(draft, mask)?;
        let files = links(root, &draft.files)?;
        let fact = new_fact(&draft, files, &Source::person(), now);
        self.write(|db| settle(db, project, None, fact, now))
    }

    pub fn keep(&mut self, project: &str, id: i64, now: i64) -> Result<()> {
        self.write(|db| {
            let was = held(db, project, id)?;
            if was.state != State::Waiting {
                return Err(Error::refused("This fact is not waiting."));
            }
            settle(db, project, Some(&was), was.clone(), now)?;
            Ok(())
        })
    }

    /// Changes a fact's words; a waiting one is kept too.
    pub fn edit(
        &mut self,
        project: &str,
        root: &Path,
        id: i64,
        draft: &Draft,
        mask: &Mask,
        now: i64,
    ) -> Result<()> {
        let draft = guard::checked(draft, mask)?;
        self.write(|db| {
            let was = held(db, project, id)?;
            let files = edited_files(root, &draft, &was.files)?;
            let next = reworded(&was, &draft, files);
            match was.state {
                State::Waiting => {
                    settle(db, project, Some(&was), next, now)?;
                }
                State::Kept => {
                    record(db, project, Some(&was), &next, "Edited", now, 0)?;
                }
                State::Replaced | State::Removed => return Err(Error::refused(GONE)),
            }
            Ok(())
        })
    }

    fn bin(&mut self, project: &str, id: i64, what: &'static str, now: i64) -> Result<()> {
        self.adjust(project, id, what, now, |was| Fact {
            state: State::Removed,
            removed_at: now,
            ..was.clone()
        })
    }

    /// Says no to a proposal; it waits in the bin.
    pub fn decline(&mut self, project: &str, id: i64, now: i64) -> Result<()> {
        self.bin(project, id, "Declined", now)
    }

    /// Moves a fact to the bin.
    pub fn remove(&mut self, project: &str, id: i64, now: i64) -> Result<()> {
        self.bin(project, id, "Removed", now)
    }

    /// The person says a doubtful fact still holds: the report is cleared, gone files are unlinked, the rest rehashed.
    pub fn still_true(&mut self, project: &str, root: &Path, id: i64, now: i64) -> Result<()> {
        self.adjust(project, id, "Still true", now, |was| {
            let files = was
                .files
                .iter()
                .filter_map(|link| links(root, std::slice::from_ref(&link.path)).ok())
                .flatten()
                .collect();
            Fact {
                files,
                reported: None,
                confirmed_at: now,
                ..was.clone()
            }
        })
    }

    pub fn pin(&mut self, project: &str, id: i64, pinned: bool, now: i64) -> Result<()> {
        let what = if pinned { "Pinned" } else { "Unpinned" };
        self.adjust(project, id, what, now, |was| Fact {
            pinned,
            ..was.clone()
        })
    }

    /// Takes a fact out of the bin, back to what it was.
    pub fn restore(&mut self, project: &str, id: i64, now: i64) -> Result<()> {
        self.write(|db| {
            let was = held(db, project, id)?;
            if was.state != State::Removed {
                return Err(Error::refused("This fact is not in the bin."));
            }
            let before: Option<String> = db.query_row(
                "SELECT before FROM history WHERE fact = ?1 ORDER BY id DESC LIMIT 1",
                [id],
                |row| row.get(0),
            )?;
            let state = before
                .and_then(|text| serde_json::from_str::<Fact>(&text).ok())
                .map(|fact| fact.state)
                .filter(|state| *state != State::Removed)
                .unwrap_or(State::Waiting);
            // A proposal the clock binned would go straight back with its old date.
            let next = Fact {
                state,
                removed_at: 0,
                created_at: now,
                ..was.clone()
            };
            record(db, project, Some(&was), &next, "Restored", now, 0)?;
            Ok(())
        })
    }

    /// Puts every fact of one change back as it was before it. A change that made a fact moves it to the bin.
    pub fn undo(&mut self, project: &str, entry: i64, now: i64) -> Result<()> {
        self.write(|db| {
            let mut group = 0;
            for (id, before) in batch(db, project, entry)? {
                let was = held(db, project, id)?;
                let next = before
                    .and_then(|text| serde_json::from_str::<Fact>(&text).ok())
                    .unwrap_or_else(|| Fact {
                        state: State::Removed,
                        removed_at: now,
                        ..was.clone()
                    });
                // Back in the bin, its thirty days start again.
                let next = match next.state {
                    State::Removed => Fact {
                        removed_at: now,
                        ..next
                    },
                    _ => next,
                };
                group = record(db, project, Some(&was), &next, "Undone", now, group)?.1;
            }
            Ok(())
        })
    }

    /// Deletes what the bin holds for good.
    pub fn empty_bin(&mut self, project: &str) -> Result<()> {
        self.write(|db| {
            for fact in all(db, project)? {
                if fact.state == State::Removed {
                    erase(db, fact.id)?;
                }
            }
            Ok(optimize(db)?)
        })
    }
}

/// The facts one change touched, each with what it was before; none for an entry of another project.
fn batch(db: &Connection, project: &str, entry: i64) -> Result<Vec<(i64, Option<String>)>> {
    let mut statement = db.prepare(
        "SELECT h.fact, h.before FROM history h JOIN facts f ON f.id = h.fact
         WHERE f.project = ?2 AND h.batch = (SELECT batch FROM history WHERE id = ?1) ORDER BY h.id DESC",
    )?;
    let rows = statement.query_map(params![entry, project], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    let found: Vec<(i64, Option<String>)> = rows.collect::<rusqlite::Result<_>>()?;
    match found.is_empty() {
        true => Err(Error::refused("There is nothing to undo.")),
        false => Ok(found),
    }
}
