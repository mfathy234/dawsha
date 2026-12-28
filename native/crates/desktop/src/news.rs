//! The news the companion tells: what finished, what asks and what stopped. Which of it is said, how finishes
//! that come together share one pill and how long a pill rests. Pure, so it is tested without a window.

use dawsha_models::Maker;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Finishes this close to each other share one pill.
pub const JOIN_WITHIN: Duration = Duration::from_millis(1500);
/// How long a pill rests; it starts again while the pointer is on it.
pub const REST: Duration = Duration::from_secs(4);
const TOLD_MAX: usize = 200;
const PILLS_MAX: usize = 8;
const NAME_MAX: usize = 60;
const LINE_MAX: usize = 90;

/// "Tell me when something finishes".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    #[default]
    All,
    Key,
    Off,
}

/// "Where".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    Companion,
    TopBar,
}

impl Show {
    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Key => "key",
            Self::Off => "off",
        }
    }

    /// Anything unreadable is Everything.
    pub fn from_id(id: Option<&str>) -> Self {
        match id {
            Some("key") => Self::Key,
            Some("off") => Self::Off,
            _ => Self::All,
        }
    }
}

impl Place {
    pub fn id(self) -> &'static str {
        match self {
            Self::Companion => "companion",
            Self::TopBar => "top",
        }
    }

    pub fn from_id(id: Option<&str>) -> Self {
        match id {
            Some("top") => Self::TopBar,
            _ => Self::Companion,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NewsPrefs {
    pub show: Show,
    pub place: Place,
}

/// Where the button on a pill goes. None of them answers anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    Session(u64),
    Run(String),
    Missions,
    /// The Releases tab of this project folder.
    Releases(String),
    /// A session's changed files.
    Changes(u64),
    Cleanup,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One worker or one session finished.
    Done,
    /// A whole job finished.
    Job,
    Release,
    Failed,
    Ask,
}

/// One thing to tell. Its words come from agents, so they are cut to one line and only ever shown as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    /// What it is about: the same key is told once.
    pub key: String,
    pub kind: Kind,
    pub name: String,
    pub line: String,
    pub maker: Option<Maker>,
    /// A helper or a task rather than a session.
    pub worker: bool,
    pub open: Open,
}

/// The first line of `text` without control or direction characters, at most `most` characters.
pub fn one_line(text: &str, most: usize) -> String {
    let line: String = text
        .trim()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    crate::ui::fit_text(line.trim(), most)
}

impl News {
    pub fn new(kind: Kind, key: impl Into<String>, name: &str) -> Self {
        Self {
            key: key.into(),
            kind,
            name: one_line(name, NAME_MAX),
            line: String::new(),
            maker: None,
            worker: false,
            open: Open::Nothing,
        }
    }

    pub fn line(mut self, line: &str) -> Self {
        self.line = one_line(line, LINE_MAX);
        self
    }

    pub fn by(mut self, maker: Maker) -> Self {
        self.maker = Some(maker);
        self
    }

    pub fn worker(mut self) -> Self {
        self.worker = true;
        self
    }

    pub fn opens(mut self, open: Open) -> Self {
        self.open = open;
        self
    }

    pub fn title(&self) -> String {
        let name = crate::ui::joined(&self.name);
        match self.kind {
            Kind::Done => format!("{name} is done"),
            Kind::Job => format!("{name} is finished"),
            Kind::Release => format!("{name} is out"),
            Kind::Failed => format!("{name} stopped"),
            Kind::Ask => format!("{name} is waiting for you"),
        }
    }
}

/// The title and the line of the pill several finishes share.
pub fn together(items: &[News]) -> (String, String) {
    let what = if items.iter().all(|item| item.worker) {
        "workers are"
    } else if items.iter().all(|item| !item.worker) {
        "sessions are"
    } else {
        "are"
    };
    let names: Vec<String> = items
        .iter()
        .map(|item| crate::ui::joined(&item.name))
        .collect();
    let line = match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first, last] => format!("{first} and {last}"),
        [first, second, last] => format!("{first}, {second} and {last}"),
        [first, second, rest @ ..] => format!("{first}, {second} and {} more", rest.len()),
    };
    (format!("{} {what} done", items.len()), line)
}

/// A pill that leaves by itself.
#[derive(Debug, Clone, PartialEq)]
struct Pill {
    items: Vec<News>,
    /// Set once it is on screen.
    until: Option<Instant>,
    joined: Instant,
}

/// What waits to be said.
#[derive(Debug, Default)]
pub struct Board {
    pills: VecDeque<Pill>,
    /// The questions: each stays until it is opened or answered.
    asks: Vec<News>,
    told: VecDeque<String>,
}

impl Board {
    /// Takes `news` unless it was told before or the person's choice keeps it quiet. `muted` is quiet hours, or
    /// a companion that does not celebrate. Returns whether it will be said.
    pub fn tell(&mut self, news: News, show: Show, muted: bool, now: Instant) -> bool {
        if self.told.contains(&news.key) {
            return false;
        }
        self.told.push_back(news.key.clone());
        if self.told.len() > TOLD_MAX {
            self.told.pop_front();
        }
        let finish = matches!(news.kind, Kind::Done | Kind::Job | Kind::Release);
        if show == Show::Off || (show == Show::Key && news.kind == Kind::Done) || (muted && finish)
        {
            return false;
        }
        if news.kind == Kind::Ask {
            self.asks.push(news);
            return true;
        }
        let shared = self.pills.back_mut().filter(|pill| {
            news.kind == Kind::Done
                && pill.items.iter().all(|item| item.kind == Kind::Done)
                && now.saturating_duration_since(pill.joined) <= JOIN_WITHIN
        });
        match shared {
            Some(pill) => {
                pill.items.push(news);
                pill.joined = now;
                pill.until = None;
            }
            None => self.pills.push_back(Pill {
                items: vec![news],
                until: None,
                joined: now,
            }),
        }
        if self.pills.len() > PILLS_MAX {
            self.pills.pop_front();
        }
        true
    }

    /// Moves the rest of the front pill on. `held` keeps it from showing yet; `hovered` keeps it from leaving.
    pub fn rest(&mut self, now: Instant, hovered: bool, held: bool) {
        let Some(pill) = self.pills.front_mut() else {
            return;
        };
        if held {
            pill.until = None;
            return;
        }
        match pill.until {
            None => pill.until = Some(now + REST),
            Some(until) if now >= until => {
                if hovered {
                    pill.until = Some(now + REST);
                } else {
                    self.pills.pop_front();
                    if let Some(next) = self.pills.front_mut() {
                        next.until = Some(now + REST);
                    }
                }
            }
            Some(_) => {}
        }
    }

    /// Drops the questions nobody waits on any more, so that the next one is told.
    pub fn answered(&mut self, waiting: impl Fn(&str) -> bool) {
        let over: Vec<String> = self
            .told
            .iter()
            .filter(|key| key.starts_with("ask") && !waiting(key))
            .cloned()
            .collect();
        self.told.retain(|key| !over.contains(key));
        self.asks.retain(|ask| !over.contains(&ask.key));
    }

    /// Whether this was told before.
    pub fn knows(&self, key: &str) -> bool {
        self.told.iter().any(|told| told == key)
    }

    /// Takes a pill off after its button was pressed.
    pub fn dismiss(&mut self, key: &str) {
        self.asks.retain(|ask| ask.key != key);
        self.pills
            .retain(|pill| pill.items.iter().all(|item| item.key != key));
    }

    pub fn clear(&mut self) {
        self.pills.clear();
        self.asks.clear();
    }

    /// What is said now: the finish or the trouble at the front, else the first question not already in view.
    pub fn front(&self, covered: impl Fn(&News) -> bool) -> Option<Vec<News>> {
        self.pills
            .front()
            .map(|pill| pill.items.clone())
            .or_else(|| {
                let ask = self.asks.iter().find(|ask| !covered(ask))?;
                Some(vec![ask.clone()])
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(key: &str) -> News {
        News::new(Kind::Done, key, key).worker()
    }

    fn said(board: &Board) -> usize {
        board.front(|_| false).map_or(0, |items| items.len())
    }

    #[test]
    fn finishes_close_together_share_a_pill_and_each_is_told_once() {
        let (mut board, start) = (Board::default(), Instant::now());
        assert!(board.tell(done("a"), Show::All, false, start));
        assert!(board.tell(done("b"), Show::All, false, start + Duration::from_secs(1)));
        assert!(!board.tell(done("a"), Show::All, false, start + Duration::from_secs(1)));
        assert_eq!(said(&board), 2);
        assert!(board.tell(done("c"), Show::All, false, start + Duration::from_secs(5)));
        assert_eq!(said(&board), 2, "a later finish waits its own turn");
        board.rest(start, false, false);
        board.rest(start + REST, true, false);
        assert_eq!(said(&board), 2, "it waits while the pointer is on it");
        board.rest(start + REST * 2, false, false);
        assert_eq!(said(&board), 1);
    }

    #[test]
    fn the_levels_and_quiet_keep_finishes_back_but_not_a_question() {
        let now = Instant::now();
        let mut board = Board::default();
        assert!(!board.tell(done("a"), Show::Key, false, now));
        assert!(board.tell(News::new(Kind::Job, "j", "j"), Show::Key, false, now));
        assert!(!board.tell(done("b"), Show::All, true, now));
        assert!(board.tell(News::new(Kind::Ask, "ask:1", "q"), Show::All, true, now));
        assert!(!board.tell(News::new(Kind::Ask, "ask:2", "q"), Show::Off, false, now));
        assert_eq!(Show::from_id(Some("nonsense")), Show::All);
        assert_eq!(Place::from_id(None), Place::Companion);
    }

    #[test]
    fn a_question_stays_until_it_is_answered() {
        let (mut board, start) = (Board::default(), Instant::now());
        let ask = News::new(Kind::Ask, "ask:1", "Ledger");
        assert!(board.tell(ask.clone(), Show::All, false, start));
        board.rest(start + REST * 9, false, false);
        board.answered(|_| true);
        assert_eq!(said(&board), 1);
        board.answered(|_| false);
        assert_eq!(said(&board), 0);
        assert!(board.tell(ask, Show::All, false, start), "a new question");
    }
}
