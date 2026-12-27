//! What the diagram editor starts from, and each change a person makes to the rows of a simple editor. Pure.

use crate::diagram_rows::{new_id, Arrow, Flow, Node, Person, Rows, Sequence, Shape, Step};

/// A kind the "Add a diagram" chooser offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Sequence,
    Flow,
    /// By hand; it has its own editor.
    Drawing,
    Text,
}

impl Start {
    pub const ALL: [Self; 4] = [Self::Sequence, Self::Flow, Self::Drawing, Self::Text];

    /// What the editor opens with, so that it is never an empty page.
    pub fn source(self) -> &'static str {
        match self {
            Self::Sequence => "sequenceDiagram\n    participant Customer\n    participant Till\n    Customer->>Till: Orders a drink",
            Self::Flow => "flowchart TD\n    A([Start])\n    B[Next step]\n    A --> B",
            Self::Drawing => "",
            Self::Text => "flowchart LR\n    A[Order] --> B[Pay]\n    B --> C[Drink]",
        }
    }

    /// The small drawing on its card; the text card shows words instead.
    pub fn tile(self) -> Option<&'static str> {
        match self {
            Self::Sequence => Some("sequenceDiagram\n    actor Customer\n    participant Till\n    Customer->>Till: Shows the card\n    Till-->>Customer: One more stamp"),
            Self::Flow => Some("flowchart TD\n    A([Pays]) --> B{Card?}\n    B -->|Yes| C[Stamp]\n    B -->|No| D[Offer one]"),
            Self::Drawing | Self::Text => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sequence => "Sequence",
            Self::Flow => "Flow",
            Self::Drawing => "Drawing",
            Self::Text => "As text",
        }
    }

    pub fn line(self) -> &'static str {
        match self {
            Self::Sequence => "Who says what to whom, in order",
            Self::Flow => "Steps, questions and arrows",
            Self::Drawing => "By hand: pen, boxes, arrows and words",
            Self::Text => "Mermaid text. Also state, table and class diagrams",
        }
    }
}

/// What a diagram's first word makes it.
pub fn title(source: &str) -> &'static str {
    let first = source
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("%%"))
        .unwrap_or_default();
    match first.split_whitespace().next().unwrap_or_default() {
        "sequenceDiagram" => "Sequence diagram",
        "flowchart" | "graph" => "Flow diagram",
        _ => "Diagram",
    }
}

/// The most people, steps, boxes or arrows the rows take.
pub const ROWS_MAX: usize = 400;
/// The most characters of one name, message or label.
pub const FIELD_MAX: usize = 200;

/// One change to the rows.
#[derive(Debug, Clone, PartialEq)]
pub enum RowChange {
    AddPerson,
    PersonName(usize, String),
    PersonKind(usize),
    PersonMove(usize, isize),
    PersonRemove(usize),
    AddMessage,
    AddNote,
    From(usize, String),
    To(usize, String),
    Dashed(usize, bool),
    NoteFrom(usize, String),
    NoteTo(usize, String),
    StepText(usize, String),
    StepMove(usize, isize),
    StepRemove(usize),
    Across(bool),
    AddNode,
    NodeShape(usize, Shape),
    NodeText(usize, String),
    NodeRemove(usize),
    AddArrow(usize),
    ArrowTo(usize, usize, String),
    ArrowLabel(usize, usize, String),
    ArrowRemove(usize, usize),
}

fn set<T: Clone>(items: &[T], at: usize, change: impl FnOnce(&T) -> T) -> Vec<T> {
    let mut next = items.to_vec();
    if let Some(item) = items.get(at) {
        next[at] = change(item);
    }
    next
}

fn moved<T: Clone>(items: &[T], at: usize, by: isize) -> Vec<T> {
    let mut next = items.to_vec();
    let to = at.checked_add_signed(by).filter(|to| *to < items.len());
    if let Some(to) = to.filter(|_| at < items.len()) {
        next.swap(at, to);
    }
    next
}

fn without<T: Clone>(items: &[T], at: usize) -> Vec<T> {
    items
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != at)
        .map(|(_, item)| item.clone())
        .collect()
}

/// A field as one line: line breaks and control characters become spaces.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(FIELD_MAX)
        .collect()
}

/// The change with its words made safe.
fn cleaned(change: &RowChange) -> RowChange {
    use RowChange as C;
    match change {
        C::PersonName(at, text) => C::PersonName(*at, clean(text)),
        C::StepText(at, text) => C::StepText(*at, clean(text)),
        C::NodeText(at, text) => C::NodeText(*at, clean(text)),
        C::ArrowLabel(at, arrow, text) => C::ArrowLabel(*at, *arrow, clean(text)),
        other => other.clone(),
    }
}

/// Whether the change adds a row the diagram has no room for.
pub fn full(rows: &Rows, change: &RowChange) -> bool {
    let held = match (rows, change) {
        (Rows::Sequence(rows), RowChange::AddPerson) => rows.people.len(),
        (Rows::Sequence(rows), RowChange::AddMessage | RowChange::AddNote) => rows.steps.len(),
        (Rows::Flow(rows), RowChange::AddNode) => rows.nodes.len(),
        (Rows::Flow(rows), RowChange::AddArrow(_)) => {
            rows.nodes.iter().map(|node| node.arrows.len()).sum()
        }
        _ => 0,
    };
    held >= ROWS_MAX
}

/// How many arrows from other boxes point at the box, which go with it.
pub fn pointing_at(flow: &Flow, at: usize) -> usize {
    let Some(node) = flow.nodes.get(at) else {
        return 0;
    };
    flow.nodes
        .iter()
        .filter(|other| other.id != node.id)
        .flat_map(|other| &other.arrows)
        .filter(|arrow| arrow.to == node.id)
        .count()
}

/// Whether a message or a note still names the person.
pub fn used(rows: &Sequence, id: &str) -> bool {
    rows.steps.iter().any(|step| match step {
        Step::Message { from, to, .. } => from == id || to == id,
        Step::Note { over, .. } => over.iter().any(|held| held == id),
    })
}

fn add_person(rows: &Sequence) -> Sequence {
    let taken: Vec<&str> = rows.people.iter().map(|p| p.id.as_str()).collect();
    let person = Person {
        id: new_id(&taken, "Someone"),
        name: "Someone".into(),
        actor: false,
    };
    let mut people = rows.people.clone();
    people.push(person);
    Sequence {
        people,
        ..rows.clone()
    }
}

/// A new message answers the last one; a note spans everybody.
fn add_step(rows: &Sequence, note: bool) -> Sequence {
    let (Some(first), Some(last)) = (rows.people.first(), rows.people.last()) else {
        return rows.clone();
    };
    let before = rows.steps.iter().rev().find_map(|step| match step {
        Step::Message {
            from, to, dashed, ..
        } => Some((from, to, *dashed)),
        Step::Note { .. } => None,
    });
    let step = if note {
        Step::Note {
            over: over(&first.id, &last.id),
            text: String::new(),
        }
    } else {
        let second = rows.people.get(1).unwrap_or(first);
        Step::Message {
            from: before.map_or(&first.id, |b| b.1).clone(),
            to: before.map_or(&second.id, |b| b.0).clone(),
            dashed: before.is_some_and(|b| !b.2),
            text: String::new(),
        }
    };
    let mut steps = rows.steps.clone();
    steps.push(step);
    Sequence {
        steps,
        ..rows.clone()
    }
}

fn over(from: &str, to: &str) -> Vec<String> {
    if from == to {
        vec![from.to_string()]
    } else {
        vec![from.to_string(), to.to_string()]
    }
}

fn step_change(step: &Step, change: &RowChange) -> Step {
    let mut next = step.clone();
    match (&mut next, change) {
        (Step::Message { from, .. }, RowChange::From(_, id)) => from.clone_from(id),
        (Step::Message { to, .. }, RowChange::To(_, id)) => to.clone_from(id),
        (Step::Message { dashed, .. }, RowChange::Dashed(_, on)) => *dashed = *on,
        (Step::Note { over: span, .. }, RowChange::NoteFrom(_, id)) => {
            *span = over(id, span.last().map_or(id.as_str(), String::as_str));
        }
        (Step::Note { over: span, .. }, RowChange::NoteTo(_, id)) => {
            *span = over(span.first().map_or(id.as_str(), String::as_str), id);
        }
        (Step::Message { text, .. } | Step::Note { text, .. }, RowChange::StepText(_, words)) => {
            text.clone_from(words)
        }
        _ => {}
    }
    next
}

fn sequence(rows: &Sequence, change: &RowChange) -> Sequence {
    let people = |people: Vec<Person>| Sequence {
        people,
        ..rows.clone()
    };
    let steps = |steps: Vec<Step>| Sequence {
        steps,
        ..rows.clone()
    };
    match change {
        RowChange::AddPerson => add_person(rows),
        RowChange::PersonName(at, name) => people(set(&rows.people, *at, |p| Person {
            name: name.clone(),
            ..p.clone()
        })),
        RowChange::PersonKind(at) => people(set(&rows.people, *at, |p| Person {
            actor: !p.actor,
            ..p.clone()
        })),
        RowChange::PersonMove(at, by) => people(moved(&rows.people, *at, *by)),
        RowChange::PersonRemove(at) => match rows.people.get(*at) {
            Some(person) if !used(rows, &person.id) => people(without(&rows.people, *at)),
            _ => rows.clone(),
        },
        RowChange::AddMessage => add_step(rows, false),
        RowChange::AddNote => add_step(rows, true),
        RowChange::StepMove(at, by) => steps(moved(&rows.steps, *at, *by)),
        RowChange::StepRemove(at) => steps(without(&rows.steps, *at)),
        RowChange::From(at, _)
        | RowChange::To(at, _)
        | RowChange::Dashed(at, _)
        | RowChange::NoteFrom(at, _)
        | RowChange::NoteTo(at, _)
        | RowChange::StepText(at, _) => steps(set(&rows.steps, *at, |s| step_change(s, change))),
        _ => rows.clone(),
    }
}

/// The next step comes after the last one.
fn add_node(rows: &Flow) -> Flow {
    let taken: Vec<&str> = rows.nodes.iter().map(|n| n.id.as_str()).collect();
    let id = new_id(&taken, "");
    let mut nodes = rows.nodes.clone();
    if let Some(last) = nodes.last_mut() {
        last.arrows.push(Arrow {
            to: id.clone(),
            label: String::new(),
        });
    }
    nodes.push(Node {
        id,
        shape: Shape::Step,
        text: String::new(),
        arrows: Vec::new(),
    });
    Flow {
        nodes,
        ..rows.clone()
    }
}

/// A new arrow goes to the first other step that has none from here yet.
fn add_arrow(rows: &Flow, node: &Node) -> Node {
    let others = || rows.nodes.iter().filter(|other| other.id != node.id);
    let free = others().find(|other| node.arrows.iter().all(|a| a.to != other.id));
    let Some(to) = free.or_else(|| others().next()) else {
        return node.clone();
    };
    let mut arrows = node.arrows.clone();
    arrows.push(Arrow {
        to: to.id.clone(),
        label: String::new(),
    });
    Node {
        arrows,
        ..node.clone()
    }
}

fn remove_node(rows: &Flow, at: usize) -> Flow {
    let Some(gone) = rows.nodes.get(at).map(|n| n.id.clone()) else {
        return rows.clone();
    };
    let nodes = without(&rows.nodes, at)
        .into_iter()
        .map(|node| Node {
            arrows: node.arrows.into_iter().filter(|a| a.to != gone).collect(),
            ..node
        })
        .collect();
    Flow {
        nodes,
        ..rows.clone()
    }
}

fn flow(rows: &Flow, change: &RowChange) -> Flow {
    let node = |at: usize, how: &dyn Fn(&Node) -> Node| Flow {
        nodes: set(&rows.nodes, at, how),
        ..rows.clone()
    };
    match change {
        RowChange::Across(across) => Flow {
            across: *across,
            ..rows.clone()
        },
        RowChange::AddNode => add_node(rows),
        RowChange::NodeShape(at, shape) => node(*at, &|n| Node {
            shape: *shape,
            ..n.clone()
        }),
        RowChange::NodeText(at, text) => node(*at, &|n| Node {
            text: text.clone(),
            ..n.clone()
        }),
        RowChange::NodeRemove(at) => remove_node(rows, *at),
        RowChange::AddArrow(at) => node(*at, &|n| add_arrow(rows, n)),
        RowChange::ArrowTo(at, arrow, to) => node(*at, &|n| Node {
            arrows: set(&n.arrows, *arrow, |a| Arrow {
                to: to.clone(),
                ..a.clone()
            }),
            ..n.clone()
        }),
        RowChange::ArrowLabel(at, arrow, label) => node(*at, &|n| Node {
            arrows: set(&n.arrows, *arrow, |a| Arrow {
                label: label.clone(),
                ..a.clone()
            }),
            ..n.clone()
        }),
        RowChange::ArrowRemove(at, arrow) => node(*at, &|n| Node {
            arrows: without(&n.arrows, *arrow),
            ..n.clone()
        }),
        _ => rows.clone(),
    }
}

/// The rows after one change; the given ones stay as they were.
pub fn apply(rows: &Rows, change: &RowChange) -> Rows {
    if full(rows, change) {
        return rows.clone();
    }
    let change = &cleaned(change);
    match rows {
        Rows::Sequence(held) => Rows::Sequence(sequence(held, change)),
        Rows::Flow(held) => Rows::Flow(flow(held, change)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram_rows::{print, read};

    #[test]
    fn a_removed_box_takes_its_arrows_and_typed_line_breaks_become_spaces() {
        let rows = read("flowchart TD\n    A[One]\n    B[Two]\n    A --> B").unwrap();
        let Rows::Flow(held) = &rows else {
            panic!("a flow");
        };
        assert_eq!(pointing_at(held, 1), 1);
        let next = apply(&rows, &RowChange::NodeRemove(1));
        assert!(!print(&next).contains("B"), "{}", print(&next));
        let next = apply(&rows, &RowChange::NodeText(0, "a\nb\tc".into()));
        let Rows::Flow(flow) = &next else {
            panic!("a flow");
        };
        assert_eq!(flow.nodes[0].text, "a b c");
    }
}
