//! Looking facts up. A session sees its own project's kept facts and the plain proposals; of another project it sees
//! only the kept facts nothing casts doubt on, and only when that project allows it.

use crate::propose::visible;
use crate::store::all;
use crate::{doubt, guard, Fact, Kind, Result, Source, State, Store, DAY};
use dawsha_sessions::search::fold;
use rusqlite::{params, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;

/// Facts in one answer.
const SHOWN: usize = 8;
/// Characters of one answer.
const LETTERS: usize = 6_000;
/// Titles listed when nothing is asked for.
const TITLES: usize = 60;
const TERMS: usize = 16;

/// Who reads, and from which project.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    pub project: &'a str,
    /// Where the files of the facts are looked at.
    pub root: &'a Path,
    pub source: &'a Source,
    /// Another project, which the window has found the caller may read.
    pub other: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub words: String,
    pub kind: Option<Kind>,
    /// Facts linked to this file come first.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub fact: Fact,
    pub doubt: Option<String>,
    /// Linked files that changed since the fact was confirmed.
    pub changed: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub facts: Vec<Hit>,
    /// Matches left out.
    pub more: usize,
    /// Only titles: nothing was asked for.
    pub titles: bool,
}

fn linked(fact: &Fact, file: Option<&str>) -> bool {
    let Some(asked) = file.map(|file| file.replace('\\', "/").to_lowercase()) else {
        return false;
    };
    fact.files.iter().any(|link| {
        let link = link.path.to_lowercase();
        asked == link || asked.ends_with(&format!("/{link}"))
    })
}

fn score(fact: &Fact, rank: f64, file: Option<&str>, now: i64) -> f64 {
    let boosts = [
        (linked(fact, file), 100.0),
        (fact.pinned, 2.0),
        (fact.state == State::Kept, 1.0),
        (now - fact.confirmed_at < 30 * DAY, 0.5),
    ];
    let boost: f64 = boosts.iter().filter(|(on, _)| *on).map(|(_, by)| by).sum();
    rank + boost
}

impl Store {
    fn ranks(&self, words: &str) -> Result<HashMap<i64, f64>> {
        let terms: Vec<String> = fold::terms(words)
            .into_iter()
            .take(TERMS)
            .map(|term| format!("\"{term}\"*"))
            .collect();
        if terms.is_empty() {
            return Ok(HashMap::new());
        }
        let mut statement = self
            .db
            .prepare_cached("SELECT rowid, bm25(words) FROM words WHERE words MATCH ?1")?;
        let rows = statement.query_map(params![terms.join(" OR ")], |row| {
            Ok((row.get::<_, i64>(0)?, -row.get::<_, f64>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn search(&mut self, reader: Reader<'_>, query: &Query, now: i64) -> Result<Found> {
        let ranks = self.ranks(&query.words)?;
        let asked = !fold::terms(&query.words).is_empty();
        let file = query.file.as_deref();
        let mut facts: Vec<Fact> = all(&self.db, reader.project)?
            .into_iter()
            .filter(|fact| match reader.other {
                true => fact.state == State::Kept,
                false => visible(fact, reader.source),
            })
            .filter(|fact| query.kind.is_none_or(|kind| fact.kind == kind))
            .filter(|fact| !asked || ranks.contains_key(&fact.id) || linked(fact, file))
            .collect();
        let rank = |fact: &Fact| ranks.get(&fact.id).copied().unwrap_or(0.0);
        facts.sort_by(|a, b| {
            score(b, rank(b), file, now)
                .total_cmp(&score(a, rank(a), file, now))
                .then(b.id.cmp(&a.id))
        });
        let titles = !asked && file.is_none();
        let mut found = shown(facts, reader, titles, now);
        for hit in &mut found.facts {
            self.hide_note(hit, reader.source)?;
        }
        if !titles {
            self.count(&found.facts, now)?;
        }
        Ok(found)
    }

    /// A report's note that holds a command or an address is for its author and the person only.
    fn hide_note(&self, hit: &mut Hit, reader: &Source) -> Result<()> {
        let Some(report) = hit.fact.reported.as_deref() else {
            return Ok(());
        };
        if hit.doubt.as_deref() != Some(report) || !guard::runnable(report) {
            return Ok(());
        }
        let author: Option<String> = self
            .db
            .query_row(
                "SELECT pane FROM history WHERE fact = ?1 AND what = 'Reported' ORDER BY id DESC LIMIT 1",
                [hit.fact.id],
                |row| row.get(0),
            )
            .optional()?;
        if author.as_deref() != Some(reader.pane.as_str()) {
            hit.doubt = report.split(": ").next().map(str::to_string);
        }
        Ok(())
    }

    fn count(&mut self, facts: &[Hit], now: i64) -> Result<()> {
        self.write(|db| {
            for hit in facts {
                db.execute(
                    "UPDATE facts SET found = found + 1, found_at = ?2 WHERE id = ?1",
                    params![hit.fact.id, now],
                )?;
            }
            Ok(())
        })
    }
}

fn size(fact: &Fact, titles: bool) -> usize {
    let mut letters = fact.title.chars().count() + 120;
    if !titles {
        letters += fact.body.chars().count() + fact.why.chars().count();
        letters += fact
            .files
            .iter()
            .map(|file| file.path.len() + 8)
            .sum::<usize>();
    }
    letters
}

/// The first facts that fit one answer, each with its doubt. Another project's doubtful facts are left out.
fn shown(facts: Vec<Fact>, reader: Reader<'_>, titles: bool, now: i64) -> Found {
    let most = if titles { TITLES } else { SHOWN };
    let total = facts.len();
    let mut found = Found {
        titles,
        ..Found::default()
    };
    let (mut letters, mut doubtful) = (0, 0);
    for fact in facts {
        if found.facts.len() >= most {
            break;
        }
        let files = doubt::files(&fact.files, reader.root);
        let doubt = doubt::reason(&fact, &files, now);
        if reader.other && doubt.is_some() {
            doubtful += 1;
            continue;
        }
        letters += size(&fact, titles);
        if letters > LETTERS && !found.facts.is_empty() {
            break;
        }
        found.facts.push(Hit {
            doubt,
            changed: files.changed,
            fact,
        });
    }
    // How much of another project is left out is not told.
    if !reader.other {
        found.more = total - doubtful - found.facts.len();
    }
    found
}
