//! Which of the thread's rows are built. Every entry gets a place: who it is, a mark of what decides its height and a
//! guess at that height. Only the entries near the screen, and the one a jump is going to, become widgets.

use super::{overlay, Draw};
use crate::app::Msg;
use crate::chat::RowKind;
use crate::chat_thread::{entries, fold_key, Entry, FOLD_LINES};
use crate::ui::thread_keep::{in_sight, key, Sight, Slot};
use crate::ui::thread_window::ThreadRows;
use crate::ui::{self, chat_rows, Role};
use iced::Element;
use std::collections::HashSet;

/// Heights a row is given until it has been measured.
const TOOL: f32 = 26.0;
const TOOL_OPEN: f32 = 200.0;
const DAY: f32 = 30.0;
const CARD: f32 = 90.0;
const LINE: f32 = 20.0;
/// About how wide one letter of a message is.
const LETTER: f32 = 6.5;

enum Part<'a> {
    /// A line above or below the entries, which is always built.
    Fixed(Element<'a, Msg>),
    Entry(usize),
}

#[derive(Default)]
struct Plan<'a> {
    slots: Vec<Slot>,
    parts: Vec<Part<'a>>,
    /// The last place holds a tool row, which the next tool row sits tight under.
    tool: bool,
}

impl<'a> Plan<'a> {
    fn gap(&mut self, tool: bool) -> f32 {
        let tight = tool && self.tool;
        self.tool = tool;
        match (self.slots.is_empty(), tight) {
            (true, _) => 0.0,
            (false, true) => 1.0,
            (false, false) => ui::tokens::SP3,
        }
    }

    fn fixed(&mut self, name: &str, at: usize, element: Element<'a, Msg>) {
        let gap = self.gap(false);
        self.slots.push(Slot {
            id: key(("fixed", name, at)),
            mark: 0,
            guess: LINE,
            gap,
        });
        self.parts.push(Part::Fixed(chat_rows::inset(element)));
    }

    fn entry(&mut self, at: usize, slot: Slot, tool: bool) {
        let gap = self.gap(tool);
        self.slots.push(Slot { gap, ..slot });
        self.parts.push(Part::Entry(at));
    }
}

/// A message's height from its words: its lines, the long ones wrapped at the column's width, as many as a folded
/// message shows.
fn guess_words(text: &str, room: f32, folded: bool) -> f32 {
    let across = (room / LETTER).max(20.0);
    let lines: f32 = text
        .split('\n')
        .map(|line| (line.len() as f32 / across).ceil().max(1.0))
        .sum();
    let most = if folded {
        FOLD_LINES as f32 + 2.0
    } else {
        lines
    };
    lines.min(most) * LINE
}

fn holds(entry: &Entry, wanted: usize) -> bool {
    match entry {
        Entry::Day(_) => false,
        Entry::Group { rows, .. } => rows.contains(&wanted),
        Entry::Row(place) => *place == wanted,
    }
}

impl<'a> Draw<'a> {
    /// The thread's lines, the ones near `sight` built.
    pub(super) fn lines(&self, sight: Sight) -> Element<'a, Msg> {
        let view = &self.app.chat.view;
        let entries = entries(&self.turns);
        let shown: HashSet<usize> = (self.skipped..self.skipped + self.rows.len()).collect();
        let mut plan = Plan::default();
        let sent = self.sent();
        if self.rows.is_empty() && sent.is_empty() {
            plan.fixed("empty", 0, self.empty());
        }
        if self.skipped > 0 {
            let words = format!("{} earlier messages not shown", self.skipped);
            plan.fixed("earlier", 0, ui::t(&self.look, Role::Body, words).into());
        }
        if let Some(line) = crate::view::rewind::tried_line(self.app, &self.look) {
            plan.fixed("tried", 0, line);
        }
        for (at, entry) in entries.iter().enumerate() {
            if let Some((slot, tool)) = self.slot(entry, &shown) {
                plan.entry(at, slot, tool);
            }
        }
        for (at, message) in sent.into_iter().enumerate() {
            plan.fixed("sent", at, message);
        }
        if let Some(working) = overlay::working_line(self) {
            plan.fixed("working", 0, working);
        }
        view.kept.look(key(self.room.to_bits()));
        let heights = view.kept.heights(&plan.slots);
        let near = in_sight(&plan.slots, &heights, ui::tokens::SP5, &sight);
        let edges = (ui::tokens::SP5, ui::tokens::SP4);
        let mut rows = ThreadRows::new(view.kept.clone(), plan.slots, edges);
        for (place, (part, near)) in plan.parts.into_iter().zip(near).enumerate() {
            let at = match part {
                Part::Fixed(element) => {
                    rows.push(place, element);
                    continue;
                }
                Part::Entry(at) => at,
            };
            let entry = &entries[at];
            if !near && !view.keep_row.is_some_and(|row| holds(entry, row)) {
                continue;
            }
            match self.entry(entry, &shown) {
                Some((element, true)) => rows.push(place, element),
                Some((element, false)) => rows.push(place, chat_rows::inset(element)),
                None => {}
            }
        }
        rows.into()
    }

    /// An entry's place without building it, and whether it is a tool row. None for what the thread does not draw.
    fn slot(&self, entry: &Entry, shown: &HashSet<usize>) -> Option<(Slot, bool)> {
        let slot = |id, mark, guess| Slot {
            id,
            mark,
            guess,
            gap: 0.0,
        };
        match entry {
            Entry::Day(at) => Some((slot(key(("day", at)), 0, DAY), false)),
            Entry::Group {
                key: name, rows, ..
            } => {
                let count = rows.iter().filter(|row| shown.contains(row)).count();
                let open = self.app.chat.view.open.contains(name);
                let inner = if open {
                    count as f32 * (TOOL + 1.0)
                } else {
                    0.0
                };
                let mark = key((open, count));
                (count > 0).then(|| (slot(key(("group", name)), mark, TOOL + inner), true))
            }
            Entry::Row(place) => self.row_slot(*place),
        }
    }

    fn row_slot(&self, place: usize) -> Option<(Slot, bool)> {
        let row = self.rows.get(place.checked_sub(self.skipped)?)?;
        let view = &self.app.chat.view;
        let session = row.session.map_or(0, |session| session.0);
        let call = row.tool.as_ref().filter(|_| row.kind == RowKind::Tool);
        let open = match (row.kind, call) {
            (_, Some(call)) => self.app.turns.open_tools.contains(&call.id),
            (RowKind::Notice, _) => view.open.contains(&format!("n:{session}:{place}")),
            (RowKind::User | RowKind::Reply, _) => view.open.contains(&fold_key(session, place)),
            _ => false,
        };
        let card = self.cards.contains_key(&place);
        let worked = self.worked.contains_key(&place);
        let id = key(("row", session, place));
        let mark = key((row.text.len(), open, card, worked, row.images.len()));
        let folded = !open && self.newest != Some(place);
        let words = match call {
            Some(_) if open => TOOL + TOOL_OPEN,
            Some(_) => TOOL,
            None => view
                .kept
                .guess(id, mark, || guess_words(row.text, self.room, folded)),
        };
        let under = if card { CARD } else { 0.0 } + if worked { LINE } else { 0.0 };
        let slot = Slot {
            id,
            mark,
            guess: words + under,
            gap: 0.0,
        };
        Some((slot, call.is_some()))
    }
}
