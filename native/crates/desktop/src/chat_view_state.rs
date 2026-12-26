//! What the Chat thread keeps between frames: parsed messages, drawn diagrams, what is open, find and the bells.

use crate::chat::Stretch;
use dawsha_chat::markdown::{parse, Block};
use dawsha_chat::ToolCard;
use iced::widget::svg;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How close to the end, in pixels, still counts as reading the latest.
pub const NEAR_BOTTOM: f32 = 80.0;
/// A diagram longer than this stays as its source.
pub const DIAGRAM_MAX: usize = 20_000;
/// How long the agent must stay idle before a watched turn counts as finished.
pub const WATCH_CONFIRM_MS: i64 = 1_500;

/// A diagram of one theme: being drawn, drawn, or why it could not be.
#[derive(Debug, Clone)]
pub enum Diagram {
    Drawing,
    Drawn(svg::Handle, f32),
    Failed(String),
}

#[derive(Debug, Default)]
pub struct Find {
    pub query: String,
    pub current: usize,
    /// Every match as its row and its place among that row's matches, in thread order.
    pub found: Vec<(usize, usize)>,
    /// The folds find opened itself, closed again with the bar.
    pub opened: Vec<String>,
}

#[derive(Debug, Default)]
pub struct ViewState {
    /// Every message of the thread, parsed once, by its text.
    pub docs: HashMap<String, Arc<Vec<Block>>>,
    /// Where each long message folds and how many lines that hides, by its text.
    folds: HashMap<String, (usize, usize)>,
    /// Open groups, long messages, summaries and diagram sources.
    pub open: HashSet<String>,
    /// When a press opened or closed one of them or a tool call, so it can move there.
    pub pressed: HashMap<String, std::time::Instant>,
    /// The person scrolled up to read; new rows do not move the thread.
    pub scrolled_up: bool,
    /// How far the thread is scrolled, as it last said.
    pub top: f32,
    /// The row a jump or find is going to, built wherever the thread is.
    pub keep_row: Option<usize>,
    /// The heights of the thread's rows, which builds only the ones near the screen.
    pub kept: crate::ui::thread_keep::Kept,
    pub find: Option<Find>,
    pub select: crate::chat_select::Select,
    /// Diagrams by the colours they were drawn in and their source.
    pub diagrams: HashMap<(crate::diagram_draw::Colors, String), Diagram>,
    /// The colours the thread was last drawn in.
    pub colors: Option<crate::diagram_draw::Colors>,
    /// The diagram whose "Add to notes" list is open.
    pub note_menu: Option<String>,
    /// The note each added diagram went to.
    pub noted: HashMap<String, String>,
    /// The diagram shown large.
    pub large_diagram: Option<String>,
    /// The messages whose turn the person asked to be told about.
    pub watched: Vec<String>,
    /// When the watched turn was last seen running.
    pub busy_at: Option<i64>,
    /// The review comment being written under a diff line.
    pub comment: Option<crate::review_drafts::ReviewDraft>,
    /// The comment a delete is asked about, and its place.
    pub delete_comment: Option<(String, String)>,
    /// The message Codex may still hold in its box.
    pub confirm: Option<crate::app::chat_view::confirm::Confirm>,
    pub summary: Option<crate::app::chat_view::summary::Summary>,
}

/// Where a message folds, as the length of its start, and how many lines that hides.
fn cut(text: &str) -> (usize, usize) {
    let (start, hidden) = crate::chat_thread::fold(text);
    (start.len(), hidden)
}

impl ViewState {
    /// Parses what is new in the thread and drops what left it.
    pub fn parse(&mut self, stretches: &[Stretch]) {
        let mut seen = HashMap::new();
        let mut folds = HashMap::new();
        for turn in stretches.iter().flat_map(|stretch| &stretch.turns) {
            let plan = match turn.tool.as_ref().and_then(|call| call.card.as_ref()) {
                Some(ToolCard::Plan(plan)) => plan.as_str(),
                _ => "",
            };
            let fold = self
                .folds
                .remove(&turn.text)
                .unwrap_or_else(|| cut(&turn.text));
            let shown = &turn.text[..fold.0];
            if turn.role != "tool" && !turn.text.is_empty() {
                folds.insert(turn.text.clone(), fold);
            }
            for text in [turn.text.as_str(), shown, turn.detail.as_str(), plan] {
                if text.is_empty() || seen.contains_key(text) || turn.role == "tool" && text != plan
                {
                    continue;
                }
                let doc = self
                    .docs
                    .remove(text)
                    .unwrap_or_else(|| Arc::new(parse(text)));
                seen.insert(text.to_string(), doc);
            }
        }
        self.docs = seen;
        self.folds = folds;
    }

    /// The start of a long message and how many lines it hides, worked out once for each text.
    pub fn fold<'t>(&self, text: &'t str) -> (&'t str, usize) {
        let (at, hidden) = self.folds.get(text).copied().unwrap_or_else(|| cut(text));
        (text.get(..at).unwrap_or(text), hidden)
    }

    /// The blocks of a message; one that was never parsed is parsed now.
    pub fn doc(&self, text: &str) -> Arc<Vec<Block>> {
        self.docs
            .get(text)
            .map_or_else(|| Arc::new(parse(text)), Arc::clone)
    }

    /// Whether what is under `key` is drawn: it is `open`, or a press is still closing it. The moment of the press
    /// comes with it.
    pub fn folded(&self, key: &str, open: bool) -> Option<Option<std::time::Instant>> {
        let since = self.pressed.get(key).copied();
        let closing =
            since.is_some_and(|since| crate::ui::motion::moving(since, crate::ui::motion::FOLD));
        (open || closing).then_some(since)
    }

    pub fn toggle(&mut self, key: String) {
        self.pressed.insert(key.clone(), std::time::Instant::now());
        if !self.open.remove(&key) {
            self.open.insert(key);
        }
    }
}
