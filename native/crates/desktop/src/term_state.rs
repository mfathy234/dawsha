//! What the window keeps for the terminal tools: the history it last asked for, the one thing open over a
//! terminal and the decoded images.

use crate::session_summary::SummaryTurn;
use crate::term_blocks::{self, Block};
use dawsha_core::ids::SessionId;
use dawsha_core::message::HistoryRow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

/// The history of one session as last read.
pub struct Cache {
    pub rows: Vec<HistoryRow>,
    pub blocks: Vec<Block>,
    /// The row of `rows` at the top of the live screen.
    pub screen_top: usize,
    /// How far the view was scrolled back when the rows were read.
    pub offset: u32,
    pub at: Instant,
}

impl Cache {
    /// The row at the top of a view scrolled `offset` rows back.
    pub fn top(&self, offset: u32) -> usize {
        self.screen_top.saturating_sub(offset as usize)
    }
}

/// What the history was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// Only to keep the bars up to date.
    Bars,
    Reading,
    Outline,
    Jump(i8),
    /// A right press at this screen row.
    Menu(usize),
    Find,
    Prompt(i8),
    CopyReply,
    /// A double click at this screen row.
    Select(usize),
    Export,
    /// Continue in the agent of this launcher.
    Handoff(usize),
}

pub enum Summary {
    Loading,
    /// Why there is nothing to show.
    Note(&'static str),
    Turns(Vec<SummaryTurn>),
}

/// The one thing open over a terminal.
pub enum Open {
    Reading {
        /// The blocks whose body is open.
        unfolded: HashSet<usize>,
    },
    Outline {
        query: String,
        index: usize,
    },
    /// The menu of a file path under the pointer.
    Path {
        at: iced::Point,
        folder: String,
        file: crate::file_links::FileRef,
    },
    Menu {
        at: iced::Point,
        block: Option<usize>,
    },
    /// Choosing the session that receives `text`.
    Pick {
        label: &'static str,
        text: String,
    },
    Summary {
        state: Summary,
        shown: usize,
    },
}

pub struct Picture {
    pub id: u32,
    pub handle: iced::widget::image::Handle,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

/// The decoded images of one pane, oldest first.
#[derive(Default)]
pub struct Pictures(VecDeque<Picture>);

/// The most decoded pixels one pane keeps.
pub const PANE_PICTURE_BYTES: usize = 32 * 1024 * 1024;
const PANE_PICTURES: usize = 64;

impl Pictures {
    pub fn add(&mut self, picture: Picture) {
        self.0.retain(|old| old.id != picture.id);
        self.0.push_back(picture);
        let mut bytes: usize = self.0.iter().map(|p| p.bytes).sum();
        while self.0.len() > PANE_PICTURES || bytes > PANE_PICTURE_BYTES {
            let Some(old) = self.0.pop_front() else { break };
            bytes -= old.bytes;
        }
    }

    pub fn get(&self, id: u32) -> Option<&Picture> {
        self.0.iter().find(|p| p.id == id)
    }
}

#[derive(Default)]
pub struct State {
    /// The supervisor said it reads messages 33 and up.
    pub rich: bool,
    /// The supervisor can drop a session's kept history.
    pub can_clear: bool,
    /// The features last told to the supervisor: images, cell width and height.
    pub told: Option<(bool, u16, u16)>,
    /// The supervisor answers programs that ask for the terminal's colours.
    pub colors: bool,
    /// The text and ground colours last told to the supervisor.
    pub colors_told: Option<(u32, u32)>,
    pub request: u64,
    pub pending: HashMap<u64, (SessionId, Want)>,
    pub cache: HashMap<SessionId, Cache>,
    pub open: Option<(SessionId, Open)>,
    /// The find bar, over the session it searches.
    pub find: Option<(SessionId, crate::term_find::Find)>,
    /// The supervisor said it reads message 36, a paste.
    pub pastes: bool,
    pub pictures: HashMap<SessionId, Pictures>,
    /// Sessions whose Reading view does not open again until they are back at the bottom.
    pub read_once: HashSet<SessionId>,
    /// The session the wheel last turned back in.
    pub wheeled_back: Option<SessionId>,
    /// The part of a line a touchpad has moved and not yet scrolled, and in which session.
    pub wheel_rest: Option<(SessionId, f32)>,
    /// How much of the mouse each session's program reads; one that reads nothing is not in it.
    pub mouse: std::collections::HashMap<SessionId, dawsha_core::message::MouseMode>,
    /// The session whose program was told that the left button is down.
    pub mouse_held: Option<SessionId>,
    /// Rows of the history briefly tinted after a jump.
    pub flash: Option<(SessionId, usize, usize)>,
    /// The pointer inside the hovered terminal, in pixels.
    pub pointer: std::cell::Cell<iced::Point>,
    /// Where the terminal last right-pressed starts in the window.
    pub origin: iced::Point,
    /// The window rectangle a copied image is cut from.
    pub shot: Option<iced::Rectangle>,
}

impl State {
    pub fn parse(&mut self, session: SessionId, cache: Cache) {
        self.cache.insert(session, cache);
    }

    pub fn blocks(&self, session: SessionId) -> &[term_blocks::Block] {
        self.cache
            .get(&session)
            .map_or(&[], |c| c.blocks.as_slice())
    }
}
