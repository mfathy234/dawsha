//! The Chat view's model: the thread of turns from the agents' session logs, which agent takes the composer, the composer's
//! text as terminal bytes and the slash-command suggestions. Nothing here draws or touches the window.

use crate::pane::Kind;
use dawsha_chat::commands::Command;
use dawsha_chat::todo::Progress;
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_skills::SkillEntry;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The text that starts every message Dawsha types into an agent during a handover; the thread leaves those out.
pub const RELAY_MARK: &str = "[Dawsha relay]";
/// How many rows of the thread the view draws, newest last.
pub const ROWS_MAX: usize = 300;
/// How often the active agent's log is read again while the chat is open.
pub const REFRESH_EVERY: Duration = Duration::from_secs(1);
/// The most of a log that is read (the head and the tail of a longer one), as the Electron chat reads it.
pub const TRANSCRIPT_MAX_BYTES: usize = 8 * 1024 * 1024;
/// How many slash-command suggestions are offered at once.
pub const SUGGESTIONS_MAX: usize = 50;

/// What a row of the thread is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A message of the user.
    User,
    /// An answer of the agent.
    Reply,
    /// A command or tool the agent ran.
    Tool,
    /// The line where the chat moved from one agent to another.
    Divider,
}

/// An action available on an image in the Chat transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatImageAction {
    /// Put the image on the system clipboard.
    Copy,
    /// Open a saved image in its default application.
    Open,
    /// Save a copy in Dawsha's paste folder.
    Save,
    /// Select the saved image in Explorer.
    Reveal,
}

/// One row of the thread as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: RowKind,
    /// Who wrote the row: "You", the agent's name or "Tool".
    pub who: String,
    pub text: String,
    /// Source session for image actions, when this row came from a session log.
    pub session: Option<SessionId>,
    /// Turn index for image actions, when this row came from a session log.
    pub turn_index: Option<usize>,
    /// Cached image handles attached to this turn.
    pub images: Vec<iced::widget::image::Handle>,
    /// Image paths that failed validation, shown beside other transcript content.
    pub image_errors: Vec<String>,
}

/// One stretch of the chat in which one agent answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub session: SessionId,
    pub kind: Kind,
    /// Which part of the agent's own log is this stretch: None is the whole log, Some(k) the turns after the k-th
    /// handover text in that log.
    pub part: Option<usize>,
    /// The turns of this stretch, as last read.
    pub turns: Vec<Turn>,
    /// The divider shown before this stretch; None for the first one.
    pub divider: Option<String>,
}

/// A validated image waiting to be typed into the active agent's composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAttachment {
    /// The resolved file path the agent receives.
    pub path: String,
    /// Decoded image handle retained so drawing does not copy the image on each frame.
    pub image: iced::widget::image::Handle,
}

/// Everything the Chat view knows.
#[derive(Debug, Default)]
pub struct ChatState {
    /// Stable identifier for this relay, preserved as the active agent changes.
    pub relay_id: Option<String>,
    /// The stretches in order; the last one is the agent that takes the composer.
    pub stretches: Vec<Stretch>,
    /// How many user turns each agent had seen when the chat last left it; a return is caught up from there.
    pub seen: HashMap<SessionId, usize>,
    /// The composer's text.
    pub draft: String,
    /// The slash commands and skills the active agent offers.
    pub commands: Vec<Command>,
    /// The to-do list the active agent last wrote, if any.
    pub todo: Option<Progress>,
    /// True while a read of the active agent's log runs.
    pub loading: bool,
    /// When the active agent's log was last read.
    pub loaded_at: Option<Instant>,
    /// Why the last read or switch failed, when it did.
    pub error: Option<String>,
    /// True while a switch is being prepared (reading the agent that is about to take over).
    pub switching: bool,
    /// Monotonic id for log and transcript work during an agent switch.
    pub switch_request: u64,
    /// The last handover transcript written for an agent, when it was too long to type inline.
    pub handover_file: Option<PathBuf>,
    /// Validated image attachments for the next message.
    pub attachments: Vec<ChatAttachment>,
    /// Cached transcript image handles keyed by session, turn and image index.
    pub image_handles: HashMap<(SessionId, usize, usize), iced::widget::image::Handle>,
    /// Monotonic id for image picker and preview work.
    pub attachment_request: u64,
}

impl ChatState {
    /// The agent that takes the composer: the last stretch's session.
    pub fn active_session(&self) -> Option<SessionId> {
        self.stretches.last().map(|stretch| stretch.session)
    }

    /// The kind of the agent that takes the composer.
    pub fn active_kind(&self) -> Option<Kind> {
        self.stretches.last().map(|stretch| stretch.kind)
    }

    /// Only the active agent takes messages; the others are read-only in the chat.
    pub fn writable(&self, session: SessionId) -> bool {
        self.active_session() == Some(session)
    }

    /// Gets an image's shared bytes for an action without copying the full image on the window thread.
    pub fn image_bytes(
        &self,
        session: SessionId,
        turn_index: usize,
        image_index: usize,
    ) -> Option<std::sync::Arc<[u8]>> {
        self.stretches
            .iter()
            .find(|stretch| stretch.session == session)?
            .turns
            .get(turn_index)?
            .image_data
            .get(image_index)
            .cloned()
    }

    /// Whether the active agent's log is due for another read.
    pub fn refresh_due(&self, now: Instant) -> bool {
        self.active_session().is_some()
            && !self.loading
            && self
                .loaded_at
                .is_none_or(|at| now.duration_since(at) >= REFRESH_EVERY)
    }

    /// Starts the chat on one agent, unless it already runs on that agent.
    pub fn start(&mut self, session: SessionId, kind: Kind) {
        if self.active_session() == Some(session) {
            return;
        }
        self.stretches = vec![Stretch {
            session,
            kind,
            part: None,
            turns: Vec::new(),
            divider: None,
        }];
        self.relay_id = Some(format!("session-{}", session.0));
        self.seen.clear();
        self.todo = None;
        self.loaded_at = None;
        self.error = None;
        self.handover_file = None;
        self.attachments.clear();
        self.attachment_request = self.attachment_request.saturating_add(1);
        self.switching = false;
        self.switch_request = self.switch_request.saturating_add(1);
    }

    /// Hands the chat to another agent after its handover text was sent. The agent that leaves has seen every turn so far,
    /// and so has the one that takes over. `prompts_before` is how many handover texts its log had before this one.
    pub fn switch(
        &mut self,
        session: SessionId,
        kind: Kind,
        prompts_before: usize,
        divider: String,
    ) {
        let total = self.user_turns();
        if let Some(leaving) = self.active_session() {
            self.seen.insert(leaving, total);
        }
        self.seen.insert(session, total);
        self.stretches.push(Stretch {
            session,
            kind,
            part: Some(prompts_before + 1),
            turns: Vec::new(),
            divider: Some(divider),
        });
        self.todo = None;
        self.loaded_at = None;
        self.error = None;
        self.handover_file = None;
        self.attachments.clear();
        self.attachment_request = self.attachment_request.saturating_add(1);
    }

    /// Stores what was read from the active agent's log. A read for an agent that is no longer active is dropped.
    pub fn apply_read(
        &mut self,
        session: SessionId,
        turns: Vec<Turn>,
        todo: Option<Progress>,
    ) -> bool {
        self.loading = false;
        if self.active_session() != Some(session) {
            return false;
        }
        if let Some(stretch) = self.stretches.last_mut() {
            self.image_handles
                .retain(|(owner, _, _), _| *owner != session);
            for (turn_index, turn) in turns.iter().enumerate() {
                for (image_index, data) in turn.image_data.iter().enumerate() {
                    self.image_handles.insert(
                        (session, turn_index, image_index),
                        iced::widget::image::Handle::from_bytes(data.as_ref().to_vec()),
                    );
                }
            }
            stretch.turns = turns;
        }
        self.todo = todo;
        self.loaded_at = Some(Instant::now());
        self.error = None;
        true
    }

    /// The number of user turns in the whole thread.
    pub fn user_turns(&self) -> usize {
        self.rows()
            .iter()
            .filter(|row| row.kind == RowKind::User)
            .count()
    }

    /// The thread from the first stretch to the last, with a divider before each switch.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for stretch in &self.stretches {
            if let Some(divider) = &stretch.divider {
                rows.push(Row {
                    kind: RowKind::Divider,
                    who: String::new(),
                    text: divider.clone(),
                    session: None,
                    turn_index: None,
                    images: Vec::new(),
                    image_errors: Vec::new(),
                });
            }
            rows.extend(stretch.turns.iter().enumerate().map(|(turn_index, turn)| {
                let images = turn
                    .image_data
                    .iter()
                    .enumerate()
                    .filter_map(|(image_index, _)| {
                        self.image_handles
                            .get(&(stretch.session, turn_index, image_index))
                            .cloned()
                    })
                    .collect();
                row_of(turn, stretch.kind, stretch.session, turn_index, images)
            }));
        }
        rows
    }

    /// The thread's last rows, the most the view draws.
    pub fn visible_rows(&self) -> Vec<Row> {
        let rows = self.rows();
        let skip = rows.len().saturating_sub(ROWS_MAX);
        rows.into_iter().skip(skip).collect()
    }

    /// The rows an agent has not seen, when it was in the chat before; None when it never was (it gets the whole chat).
    pub fn missed_rows(&self, session: SessionId) -> Option<Vec<Row>> {
        let seen = *self.seen.get(&session)?;
        let mut turn = 0usize;
        let mut missed = Vec::new();
        for row in self.rows() {
            if row.kind == RowKind::Divider {
                continue;
            }
            if row.kind == RowKind::User {
                turn += 1;
            }
            if turn > seen {
                missed.push(row);
            }
        }
        Some(missed)
    }
}

fn row_of(
    turn: &Turn,
    kind: Kind,
    session: SessionId,
    turn_index: usize,
    images: Vec<iced::widget::image::Handle>,
) -> Row {
    match turn.role.as_str() {
        "user" => Row {
            kind: RowKind::User,
            who: "You".into(),
            text: turn.text.clone(),
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_errors: turn.image_errors.clone(),
        },
        "tool" => Row {
            kind: RowKind::Tool,
            who: "Tool".into(),
            text: turn.text.clone(),
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_errors: turn.image_errors.clone(),
        },
        _ => Row {
            kind: RowKind::Reply,
            who: kind.label().into(),
            text: turn.text.clone(),
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_errors: turn.image_errors.clone(),
        },
    }
}

/// Whether a turn is a handover text Dawsha typed into an agent.
pub fn is_handover(turn: &Turn) -> bool {
    turn.role == "user" && turn.text.trim_start().starts_with(RELAY_MARK)
}

/// The turns of one part of an agent's log: every turn that is not a handover text, from the part that `part` names.
pub fn part_of(turns: &[Turn], part: Option<usize>) -> Vec<Turn> {
    let mut seen_handovers = 0usize;
    let mut out = Vec::new();
    for turn in turns {
        if is_handover(turn) {
            seen_handovers += 1;
        } else if part.is_none_or(|k| k == seen_handovers) {
            out.push(turn.clone());
        }
    }
    out
}

/// How many handover texts are in an agent's log.
pub fn handovers_in(turns: &[Turn]) -> usize {
    turns.iter().filter(|turn| is_handover(turn)).count()
}

/// The composer's text as the bytes typed into the terminal: control characters dropped and line breaks made into spaces,
/// as typing it there would. None when nothing is left to send.
pub fn composer_bytes(text: &str) -> Option<Vec<u8>> {
    let cleaned: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    let flat = cleaned
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!flat.is_empty()).then(|| flat.into_bytes())
}

/// The key that sends what was typed: Enter.
pub const SUBMIT: &[u8] = b"\r";

/// How long to wait between typing a message and pressing Enter; Codex needs a pause past its paste window.
pub fn submit_delay(kind: Kind) -> Duration {
    Duration::from_millis(match kind {
        Kind::Codex => 200,
        Kind::Antigravity => 100,
        Kind::Claude | Kind::Shell => 40,
    })
}

/// The slash-command name being typed, when the draft is one word that starts with a slash.
fn command_query(draft: &str) -> Option<&str> {
    let rest = draft.strip_prefix('/')?;
    (!rest.chars().any(char::is_whitespace)).then_some(rest)
}

/// The commands that match what is typed after the slash, best matches first; empty when the draft is not a command.
pub fn suggestions(draft: &str, commands: &[Command]) -> Vec<Command> {
    let Some(query) = command_query(draft) else {
        return Vec::new();
    };
    let mut scored: Vec<(u32, usize, &Command)> = commands
        .iter()
        .enumerate()
        .filter_map(|(index, command)| {
            fuzzy_score(query, &command.name).map(|score| (score, index, command))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(SUGGESTIONS_MAX)
        .map(|(_, _, command)| command.clone())
        .collect()
}

/// How well a query matches a name: a prefix beats a substring, which beats letters found in order; None when they do not match.
pub fn fuzzy_score(query: &str, name: &str) -> Option<u32> {
    let query = query.to_lowercase();
    let name = name.to_lowercase();
    if query.is_empty() {
        return Some(1);
    }
    if name.starts_with(&query) {
        return Some(300);
    }
    if name.contains(&query) {
        return Some(200);
    }
    let mut wanted = query.chars().peekable();
    for c in name.chars() {
        if wanted.peek() == Some(&c) {
            wanted.next();
        }
    }
    wanted.peek().is_none().then_some(100)
}

/// The skills and agents of the Dawsha inventory that Claude offers as slash commands.
pub fn skill_commands(entries: &[SkillEntry]) -> Vec<Command> {
    entries
        .iter()
        .filter_map(|entry| {
            let scope = if entry.kind == "skill" {
                "skill"
            } else if entry.scope == "shared" {
                "shared"
            } else {
                return None;
            };
            Some(Command {
                name: entry.name.clone(),
                description: entry.description.clone().unwrap_or_default(),
                scope: scope.into(),
            })
        })
        .collect()
}
