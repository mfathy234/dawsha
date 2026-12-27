//! What an agent may do: propose a fact and report what it found. It never deletes and never edits one in place.

use crate::guard::{self, Mask};
use crate::store::{all, change, load, Stamp};
use crate::{
    parse_label, place, Draft, Error, Fact, FileLink, Result, Source, State, Store,
    CONFIRMS_PER_SESSION, NOTE_MAX, REPORTS_PER_SESSION, WAITING_MAX,
};
use rusqlite::Connection;
use std::path::Path;

/// Near-duplicates named when a fact is not saved.
const SIMILAR_SHOWN: usize = 3;
const NO_FACT: &str = "No such fact. Read them with knowledge_search.";

/// What became of a proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Waiting(Box<Fact>),
    /// Not saved: these already say about the same.
    Similar(Vec<Fact>),
}

/// What an agent found when it checked a fact against the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Confirmed,
    Wrong,
    Outdated,
}

impl Mark {
    pub fn parse(word: &str) -> Option<Mark> {
        match word {
            "confirmed" => Some(Mark::Confirmed),
            "wrong" => Some(Mark::Wrong),
            "outdated" => Some(Mark::Outdated),
            _ => None,
        }
    }
}

/// Whether a session may see a fact of its own project.
pub(crate) fn visible(fact: &Fact, caller: &Source) -> bool {
    match fact.state {
        State::Kept => true,
        State::Waiting => !fact.runnable || fact.source.is(caller),
        State::Replaced | State::Removed => false,
    }
}

/// The linked files with their hashes; one that is not a file inside the checkout is refused.
pub(crate) fn links(checkout: &Path, paths: &[String]) -> Result<Vec<FileLink>> {
    paths
        .iter()
        .map(|given| {
            place::file_in(checkout, given)
                .and_then(|(path, full)| {
                    let hash = place::hash(&full)?;
                    Some(FileLink { path, hash })
                })
                .ok_or_else(|| Error::refused("Every file must be one inside the project."))
        })
        .collect()
}

pub(crate) fn new_fact(draft: &Draft, files: Vec<FileLink>, source: &Source, now: i64) -> Fact {
    let text = format!("{}\n{}\n{}", draft.title, draft.body, draft.why);
    Fact {
        id: 0,
        kind: draft.kind,
        title: draft.title.clone(),
        body: draft.body.clone(),
        why: draft.why.clone(),
        files,
        source: source.clone(),
        state: State::Waiting,
        pinned: false,
        runnable: guard::runnable(&text),
        created_at: now,
        confirmed_at: 0,
        found: 0,
        found_at: 0,
        reported: None,
        replaces: draft.replaces,
        removed_at: 0,
    }
}

fn room(held: &[Fact], source: &Source, most: usize) -> Result<()> {
    let mine = held.iter().filter(|fact| fact.source.is(source)).count();
    if mine >= most {
        return Err(Error::refused(format!(
            "This session already suggested {most} facts, the most the person allows. Suggest no more."
        )));
    }
    let waiting = held
        .iter()
        .filter(|fact| fact.state == State::Waiting)
        .count();
    if waiting >= WAITING_MAX {
        return Err(Error::refused(
            "Too many facts wait for the person. Suggest no more for now.",
        ));
    }
    Ok(())
}

/// The facts the caller sees that say about the same as the draft; the one it replaces must be one of those it sees.
fn alike(held: &[Fact], draft: &Draft, source: &Source) -> Result<Vec<Fact>> {
    let mut seen = held.iter().filter(|fact| visible(fact, source));
    match draft.replaces {
        Some(old) => match seen.any(|fact| fact.id == old) {
            true => Ok(Vec::new()),
            false => Err(Error::refused(NO_FACT)),
        },
        None => Ok(seen
            .filter(|fact| guard::similar(&fact.title, &draft.title))
            .take(SIMILAR_SHOWN)
            .cloned()
            .collect()),
    }
}

impl Store {
    /// How many facts one session may suggest.
    #[must_use]
    pub fn allowing(self, per_session: usize) -> Self {
        Self {
            per_session,
            ..self
        }
    }

    /// Saves a proposal for the person to keep. `checkout` is where the calling session works.
    pub fn propose(
        &mut self,
        project: &str,
        checkout: &Path,
        draft: &Draft,
        source: &Source,
        mask: &Mask,
        now: i64,
    ) -> Result<Saved> {
        let draft = guard::checked(draft, mask)?;
        guard::no_order(&format!("{}\n{}\n{}", draft.title, draft.body, draft.why))?;
        let files = links(checkout, &draft.files)?;
        let most = self.per_session;
        self.write(|db| {
            let held = all(db, project)?;
            let close = alike(&held, &draft, source)?;
            if !close.is_empty() {
                return Ok(Saved::Similar(close));
            }
            room(&held, source, most)?;
            let fact = new_fact(&draft, files, source, now);
            let stamp = Stamp {
                who: source,
                what: "Suggested",
                now,
            };
            let (id, _) = change(db, project, None, &fact, stamp, 0)?;
            Ok(Saved::Waiting(Box::new(Fact { id, ..fact })))
        })
    }

    /// Records what an agent found about a fact it can see.
    #[allow(clippy::too_many_arguments)]
    pub fn mark(
        &mut self,
        project: &str,
        checkout: &Path,
        id: &str,
        mark: Mark,
        note: &str,
        source: &Source,
        mask: &Mask,
        now: i64,
    ) -> Result<Fact> {
        let note = checked_note(mark, note, mask)?;
        let id = parse_label(id).ok_or_else(|| Error::refused(NO_FACT))?;
        self.write(|db| {
            let held = load(db, project, id)?
                .filter(|fact| visible(fact, source))
                .ok_or_else(|| Error::refused(NO_FACT))?;
            let (next, what) = match mark {
                Mark::Confirmed => {
                    let full = "This session confirmed enough facts.";
                    marks_left(db, source, "Confirmed", CONFIRMS_PER_SESSION, full)?;
                    (confirmed(&held, checkout, now), "Confirmed")
                }
                _ => {
                    let full = "This session reported enough facts. Tell the person.";
                    marks_left(db, source, "Reported", REPORTS_PER_SESSION, full)?;
                    let word = if mark == Mark::Wrong {
                        "wrong"
                    } else {
                        "outdated"
                    };
                    let reported = format!("{} says this is {word}: {note}", source.name());
                    let next = Fact {
                        reported: Some(reported),
                        ..held.clone()
                    };
                    (next, "Reported")
                }
            };
            let stamp = Stamp {
                who: source,
                what,
                now,
            };
            change(db, project, Some(&held), &next, stamp, 0)?;
            Ok(next)
        })
    }
}

fn checked_note(mark: Mark, note: &str, mask: &Mask) -> Result<String> {
    let note = guard::field(note, NOTE_MAX, false, "note")?;
    if mark != Mark::Confirmed && note.is_empty() {
        return Err(Error::refused("Say in the note what is true instead."));
    }
    guard::no_secret(&note, mask)?;
    guard::no_order(&note)?;
    Ok(note)
}

/// A confirmation refreshes the hashes of the files that are still there; it never clears an agent's report.
fn confirmed(fact: &Fact, checkout: &Path, now: i64) -> Fact {
    let files = fact
        .files
        .iter()
        .map(|link| {
            let hash =
                place::file_in(checkout, &link.path).and_then(|(_, full)| place::hash(&full));
            FileLink {
                path: link.path.clone(),
                hash: hash.unwrap_or_else(|| link.hash.clone()),
            }
        })
        .collect();
    Fact {
        files,
        confirmed_at: now,
        ..fact.clone()
    }
}

fn marks_left(db: &Connection, source: &Source, what: &str, most: usize, full: &str) -> Result<()> {
    let made: i64 = db.query_row(
        "SELECT COUNT(*) FROM history WHERE what = ?1 AND pane = ?2",
        [what, &source.pane],
        |row| row.get(0),
    )?;
    match made < most as i64 {
        true => Ok(()),
        false => Err(Error::refused(full)),
    }
}
