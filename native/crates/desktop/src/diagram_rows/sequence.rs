//! `sequenceDiagram` read into people and steps, and written back.

use super::{decode, encode, id_end, not_simple, reserved};
use super::{Line, NotSimple, Person, Refusal, Sequence, Step, MAX_ROWS, TOO_MANY};
use std::collections::HashMap;

/// An empty name, which Mermaid cannot write as nothing.
const NO_NAME: &str = "#8203;";

const UNKNOWN: Refusal = "a line this editor does not understand";

#[derive(Default)]
struct Reading {
    people: Vec<Person>,
    /// Where each id is in `people`, and whether a line declared it.
    seen: HashMap<String, (usize, bool)>,
    steps: Vec<Step>,
}

pub(super) fn read<'a>(lines: impl Iterator<Item = Line<'a>>) -> Result<Sequence, NotSimple> {
    let mut reading = Reading::default();
    for (number, line) in lines {
        reading
            .line(line)
            .and_then(|()| {
                let rows = reading.people.len().max(reading.steps.len());
                (rows <= MAX_ROWS).then_some(()).ok_or(TOO_MANY)
            })
            .map_err(|reason| not_simple(number, reason))?;
    }
    Ok(Sequence {
        people: reading.people,
        steps: reading.steps,
    })
}

fn command_reason(word: &str) -> Option<Refusal> {
    Some(match word {
        "alt" | "else" => "an alt block",
        "loop" => "a loop block",
        "opt" => "an optional block",
        "par" | "par_over" | "and" => "a parallel block",
        "critical" | "option" => "a critical block",
        "break" => "a break block",
        "rect" => "a coloured area",
        "box" => "a box around people",
        "end" => "the end of a block",
        "autonumber" => "automatic numbering",
        "activate" | "deactivate" => "an activation bar",
        "create" | "destroy" => "a person who appears or leaves midway",
        "title" => "a title",
        "link" | "links" | "properties" | "details" => "a menu of links",
        "accTitle" | "accDescr" => "an accessibility description",
        _ => return None,
    })
}

impl Reading {
    fn line(&mut self, line: &str) -> Result<(), Refusal> {
        if line.starts_with("%%{") {
            return Err("a directive");
        }
        if line.contains("%%") {
            return Err("a comment");
        }
        let (word, rest) = line.split_at(line.find([' ', '\t', ':']).unwrap_or(line.len()));
        match word {
            "participant" => self.declare(rest.trim(), false),
            "actor" => self.declare(rest.trim(), true),
            "Note" | "note" => self.note(rest.trim()),
            _ => match command_reason(word) {
                Some(reason) => Err(reason),
                None => self.message(line),
            },
        }
    }

    fn declare(&mut self, rest: &str, actor: bool) -> Result<(), Refusal> {
        if rest.contains("@{") {
            return Err("a special kind of person");
        }
        let (id, name) = match rest.split_once(" as ") {
            Some((id, name)) => (id.trim(), Some(name.trim())),
            None => (rest, None),
        };
        let name = match name {
            Some(NO_NAME) => String::new(),
            Some(name) => label(name)?,
            None => id.to_string(),
        };
        let at = self.person(id)?;
        let declared = self.seen.get_mut(id).map(|seen| &mut seen.1);
        if declared.is_some_and(|declared| std::mem::replace(declared, true)) {
            return Err("a person listed twice");
        }
        self.people[at] = Person {
            id: id.to_string(),
            name,
            actor,
        };
        Ok(())
    }

    /// The place of a person, added on first use.
    fn person(&mut self, id: &str) -> Result<usize, Refusal> {
        if id.is_empty() || id_end(id) != id.len() {
            return Err("a name with spaces or symbols");
        }
        if reserved(id) && !matches!(id, "o" | "x" | "O" | "X") {
            return Err("a reserved word used as a name");
        }
        if let Some(&(at, _)) = self.seen.get(id) {
            return Ok(at);
        }
        let at = self.people.len();
        self.seen.insert(id.to_string(), (at, false));
        self.people.push(Person {
            id: id.to_string(),
            name: id.to_string(),
            actor: false,
        });
        Ok(at)
    }

    fn note(&mut self, rest: &str) -> Result<(), Refusal> {
        if rest.starts_with("left of ") || rest.starts_with("right of ") {
            return Err("a note beside a person");
        }
        let (over, text) = rest
            .strip_prefix("over ")
            .and_then(|rest| rest.split_once(':'))
            .ok_or(UNKNOWN)?;
        let over = over.trim();
        let mut ids = Vec::new();
        // A lone comma is a note over nobody.
        for id in over.split(',').filter(|_| over != ",") {
            let id = id.trim();
            self.person(id)?;
            ids.push(id.to_string());
        }
        self.steps.push(Step::Note {
            over: ids,
            text: label(text.trim())?,
        });
        Ok(())
    }

    fn message(&mut self, line: &str) -> Result<(), Refusal> {
        let (from, rest) = line.split_at(id_end(line));
        let rest = rest.trim_start();
        let (dashed, rest) = if let Some(rest) = rest.strip_prefix("-->>") {
            (true, rest)
        } else if let Some(rest) = rest.strip_prefix("->>") {
            (false, rest)
        } else if rest.starts_with(['-', '<', '\\', '/']) {
            return Err("a different kind of arrow");
        } else {
            return Err(UNKNOWN);
        };
        let rest = rest.trim_start();
        if rest.starts_with(['+', '-']) {
            return Err("an activation bar");
        }
        let (to, rest) = rest.split_at(id_end(rest));
        let text = rest
            .trim_start()
            .strip_prefix(':')
            .ok_or("a message without a colon after the names")?;
        self.person(from)?;
        self.person(to)?;
        self.steps.push(Step::Message {
            from: from.to_string(),
            to: to.to_string(),
            dashed,
            text: label(text.trim())?,
        });
        Ok(())
    }
}

/// Mermaid ends a statement at a `;`, so one outside a code is refused.
fn label(raw: &str) -> Result<String, Refusal> {
    let mut parts = raw.split(';');
    parts.next_back();
    let coded = |part: &str| {
        part.rsplit_once('#').is_some_and(|(_, code)| {
            !code.is_empty() && code.bytes().all(|b| b.is_ascii_alphanumeric())
        })
    };
    if !parts.all(coded) {
        return Err("a semicolon");
    }
    decode(raw)
}

pub(super) fn print(rows: &Sequence) -> String {
    let mut out = String::from("sequenceDiagram\n");
    for person in &rows.people {
        let kind = if person.actor { "actor" } else { "participant" };
        let name = match person.name.as_str() {
            "" => format!(" as {NO_NAME}"),
            name if name == person.id => String::new(),
            name => format!(" as {}", encode(name)),
        };
        out.push_str(&format!("    {kind} {}{name}\n", person.id));
    }
    for step in &rows.steps {
        match step {
            Step::Message {
                from,
                to,
                dashed,
                text,
            } => {
                let arrow = if *dashed { "-->>" } else { "->>" };
                out.push_str(&format!("    {from}{arrow}{to}: {}\n", encode(text)));
            }
            Step::Note { over, text } => {
                let over = if over.is_empty() {
                    ",".to_string()
                } else {
                    over.join(",")
                };
                out.push_str(&format!("    Note over {over}: {}\n", encode(text)));
            }
        }
    }
    out
}
