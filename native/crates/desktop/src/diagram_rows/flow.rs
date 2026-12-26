//! `flowchart` and `graph` read into boxes and arrows, and written back.

use super::{decode, encode, id_end, not_simple};
use super::{Arrow, Flow, Line, Node, NotSimple, Refusal, Shape, MAX_ROWS, TOO_MANY};
use std::collections::{HashMap, HashSet};

const UNKNOWN: Refusal = "a line this editor does not understand";
const SHAPE: Refusal = "a different box shape";

#[derive(Default)]
struct Reading {
    across: bool,
    nodes: Vec<Node>,
    seen: HashMap<String, usize>,
    /// The boxes whose shape and text a line has given.
    described: HashSet<usize>,
}

/// One mention of a box: its id, and its shape and text when the line gives them.
struct Mention<'a> {
    id: &'a str,
    look: Option<(Shape, String)>,
}

pub(super) fn read<'a>(
    header: Line<'a>,
    lines: impl Iterator<Item = Line<'a>>,
) -> Result<Flow, NotSimple> {
    let mut reading = Reading::default();
    let (number, header) = header;
    let (header, rest) = header.split_once(';').unwrap_or((header, ""));
    reading.across = across(header.trim()).map_err(|reason| not_simple(number, reason))?;
    for (number, line) in std::iter::once((number, rest.trim())).chain(lines) {
        reading
            .line(line)
            .map_err(|reason| not_simple(number, reason))?;
    }
    Ok(Flow {
        across: reading.across,
        nodes: reading.nodes,
    })
}

fn across(header: &str) -> Result<bool, Refusal> {
    let mut words = header.split_whitespace();
    if !matches!(words.next(), Some("flowchart" | "graph")) {
        return Err("a different kind of diagram");
    }
    let across = match words.next() {
        None | Some("TD" | "TB") => false,
        Some("LR") => true,
        Some("RL" | "BT") => return Err("a right-to-left or bottom-to-top direction"),
        Some(_) => return Err(UNKNOWN),
    };
    words.next().map_or(Ok(across), |_| Err(UNKNOWN))
}

fn command_reason(word: &str) -> Option<Refusal> {
    Some(match word {
        word if word.starts_with("subgraph") => "a group of boxes",
        "end" => "the end of a group",
        "style" | "classDef" | "class" | "linkStyle" => "a style",
        "click" => "a click action",
        "direction" => "a direction change",
        "accTitle" | "accDescr" => "an accessibility description",
        "graph" | "flowchart" => "a second diagram heading",
        _ => return None,
    })
}

impl Reading {
    /// Reads the `;`-separated statements of one line, each a box or a chain of arrows.
    fn line(&mut self, line: &str) -> Result<(), Refusal> {
        if line.starts_with("%%{") {
            return Err("a directive");
        }
        let mut rest = line;
        loop {
            rest = rest.trim_start_matches([' ', '\t', ';']);
            if rest.is_empty() {
                return Ok(());
            }
            rest = self.statement(rest)?;
        }
    }

    fn statement<'a>(&mut self, text: &'a str) -> Result<&'a str, Refusal> {
        let (mut from, mut rest) = self.node(text)?;
        loop {
            rest = rest.trim_start();
            if rest.is_empty() || rest.starts_with(';') {
                return Ok(rest);
            }
            let (label, after) = arrow(rest)?;
            let (to, after) = self.node(after.trim_start())?;
            let arrow = Arrow {
                to: self.nodes[to].id.clone(),
                label,
            };
            self.nodes[from].arrows.push(arrow);
            (from, rest) = (to, after);
        }
    }

    fn node<'a>(&mut self, text: &'a str) -> Result<(usize, &'a str), Refusal> {
        let (mention, rest) = mention(text)?;
        let at = match self.seen.get(mention.id) {
            Some(&at) => at,
            None => self.add(mention.id)?,
        };
        if let Some((shape, label)) = mention.look {
            let node = &mut self.nodes[at];
            let again = !self.described.insert(at);
            if again && (node.shape != shape || node.text != label) {
                return Err("a box described twice in different ways");
            }
            node.shape = shape;
            node.text = label;
        }
        Ok((at, rest))
    }

    fn add(&mut self, id: &str) -> Result<usize, Refusal> {
        if self.nodes.len() >= MAX_ROWS {
            return Err(TOO_MANY);
        }
        let at = self.nodes.len();
        self.seen.insert(id.to_string(), at);
        self.nodes.push(Node {
            id: id.to_string(),
            shape: Shape::Step,
            text: id.to_string(),
            arrows: Vec::new(),
        });
        Ok(at)
    }
}

fn mention(text: &str) -> Result<(Mention<'_>, &str), Refusal> {
    if text.starts_with("%%") {
        return Err("a comment");
    }
    let (id, rest) = text.split_at(id_end(text));
    if let Some(reason) = command_reason(id) {
        return Err(reason);
    }
    if id.is_empty() {
        return Err(UNKNOWN);
    }
    let (shape, close, inside) = if let Some(inside) = rest.strip_prefix("([") {
        (Shape::Round, "])", inside)
    } else if ["[[", "[(", "[/", "[\\", "((", "{{"]
        .iter()
        .any(|open| rest.starts_with(open))
        || rest.starts_with(['(', '>', '@'])
    {
        return Err(SHAPE);
    } else if let Some(inside) = rest.strip_prefix('[') {
        (Shape::Step, "]", inside)
    } else if let Some(inside) = rest.strip_prefix('{') {
        (Shape::Question, "}", inside)
    } else if rest.starts_with(":::") {
        return Err("a style");
    } else {
        return Ok((Mention { id, look: None }, rest));
    };
    let (label, rest) = label(inside, close)?;
    if rest.starts_with(":::") {
        return Err("a style");
    }
    let look = Some((shape, label));
    Ok((Mention { id, look }, rest))
}

/// A label up to its closing mark, quoted or plain, and what follows the mark.
fn label<'a>(text: &'a str, close: &str) -> Result<(String, &'a str), Refusal> {
    const OPEN: Refusal = "a bracket or quote that is not closed";
    if let Some(quoted) = text.trim_start().strip_prefix('"') {
        let (label, rest) = quoted.split_once('"').ok_or(OPEN)?;
        let rest = rest.trim_start().strip_prefix(close).ok_or(OPEN)?;
        return Ok((decode(label)?, rest));
    }
    let (label, rest) = text.split_once(close).ok_or(OPEN)?;
    if label.contains(['[', ']', '(', ')', '{', '}', '"', '|']) {
        return Err("brackets or quotes in a label that is not in quotes");
    }
    if label.contains("%%") {
        return Err("a comment");
    }
    Ok((decode(label.trim())?, rest))
}

/// A `-->` with its optional `|label|`, and what follows.
fn arrow(text: &str) -> Result<(String, &str), Refusal> {
    let Some(rest) = text.strip_prefix("-->") else {
        return Err(if text.starts_with("%%") {
            "a comment"
        } else if text.starts_with('&') {
            "several boxes joined with &"
        } else if text.starts_with(":::") {
            "a style"
        } else if text.starts_with(['-', '=', '.', '<', '~', 'o', 'x']) {
            "a different kind of arrow"
        } else {
            UNKNOWN
        });
    };
    if rest.starts_with(['-', '>']) {
        return Err("a different kind of arrow");
    }
    match rest.trim_start().strip_prefix('|') {
        Some(inside) => label(inside, "|"),
        None => Ok((String::new(), rest)),
    }
}

/// Every box first, in order, then every arrow in the order of its box.
/// An arrow to a box that is not there is left out.
pub(super) fn print(rows: &Flow) -> String {
    let direction = if rows.across { "LR" } else { "TD" };
    let mut out = format!("flowchart {direction}\n");
    for node in &rows.nodes {
        let (open, close) = match node.shape {
            Shape::Step => ("[", "]"),
            Shape::Question => ("{", "}"),
            Shape::Round => ("([", "])"),
        };
        let text = encode(&node.text);
        out.push_str(&format!("    {}{open}\"{text}\"{close}\n", node.id));
    }
    let ids: HashSet<&str> = rows.nodes.iter().map(|node| node.id.as_str()).collect();
    for node in &rows.nodes {
        for arrow in node.arrows.iter().filter(|a| ids.contains(a.to.as_str())) {
            let label = match arrow.label.as_str() {
                "" => String::new(),
                label => format!("|\"{}\"|", encode(label)),
            };
            out.push_str(&format!("    {} -->{label} {}\n", node.id, arrow.to));
        }
    }
    out
}
