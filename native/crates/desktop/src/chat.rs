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
/// The most of a log that is read (the head and the tail of a longer one), as the Dawsha 1 chat reads it.
pub const TRANSCRIPT_MAX_BYTES: usize = 8 * 1024 * 1024;
/// How many slash-command suggestions are offered at once.
pub const SUGGESTIONS_MAX: usize = 50;
/// Maximum number of decoded transcript image handles kept in one chat.
pub const CHAT_IMAGE_CACHE_MAX: usize = 24;
/// Maximum encoded image bytes retained by one chat at a time.
pub const CHAT_IMAGE_BYTES_MAX: usize = 32 * 1024 * 1024;

/// A worker-prepared image handle and the bytes it represents.
pub type PreparedChatImage = (
    usize,
    usize,
    std::sync::Arc<[u8]>,
    iced::widget::image::Handle,
);

/// Cached transcript bytes and decoded handles keyed by local turn and image index.
pub type CachedChatImages =
    HashMap<(usize, usize), (std::sync::Arc<[u8]>, iced::widget::image::Handle)>;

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
    /// A quiet row of the log itself: the agent was stopped, or summed the conversation up.
    Notice,
}

/// An action available on an image in the Chat transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatImageAction {
    /// Put the image on the system clipboard.
    Copy,
    /// Open a saved image in its default application.
    Open,
    /// Select the saved image in Explorer.
    Reveal,
}

/// The picture currently open over the Chat thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatLightbox {
    /// The session whose message contains this picture.
    pub session: SessionId,
    /// The index of the message in its session's transcript stretch.
    pub turn_index: usize,
    /// The image index in that message.
    pub image_index: usize,
}

/// A row borrowed from the log, as each frame draws it.
pub type ShownRow<'a> = Row<&'a str, &'a dawsha_chat::ToolCall, &'a [String]>;

/// One row of the thread as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<S = String, C = Box<dawsha_chat::ToolCall>, E = Vec<String>> {
    pub kind: RowKind,
    /// Who wrote the row: "You", the agent's name or "Tool".
    pub who: S,
    pub text: S,
    /// The call behind a tool row.
    pub tool: Option<C>,
    /// Source session for image actions, when this row came from a session log.
    pub session: Option<SessionId>,
    /// Turn index for image actions, when this row came from a session log.
    pub turn_index: Option<usize>,
    /// Cached image handles attached to this turn.
    pub images: Vec<iced::widget::image::Handle>,
    /// Original image indices for retained handles.
    pub image_indices: Vec<usize>,
    /// Image paths that failed validation, shown beside other transcript content.
    pub image_errors: E,
}

impl ShownRow<'_> {
    fn owned(self) -> Row {
        Row {
            kind: self.kind,
            who: self.who.to_string(),
            text: self.text.to_string(),
            tool: self.tool.map(|call| Box::new(call.clone())),
            session: self.session,
            turn_index: self.turn_index,
            images: self.images,
            image_indices: self.image_indices,
            image_errors: self.image_errors.to_vec(),
        }
    }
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
    /// The model that answered, as its replies are headed; None when nothing says which.
    pub model: Option<String>,
}

/// A checked file waiting to be typed into the active agent's composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatAttachment {
    /// The resolved file path the agent receives.
    pub path: String,
    /// The picture, for an image; decoded once so drawing does not copy it on each frame.
    pub image: Option<iced::widget::image::Handle>,
}

/// Everything the Chat view knows.
#[derive(Debug, Default)]
pub struct ChatState {
    /// Whether the pane shows this chat in place of its terminal.
    pub shown: bool,
    /// Its pane has been open, so the chat goes when the pane does.
    pub had_pane: bool,
    /// The screen the log was last read for.
    pub read_seq: u64,
    /// What was kept across restarts has been put back.
    pub hydrated: bool,
    /// The model picked for the next message, when it was picked here.
    pub choice: Option<crate::model_list::Choice>,
    /// The message on its way to another model.
    pub next: Option<crate::model_list::Outgoing>,
    /// What each agent of this chat was last set to.
    pub running: HashMap<SessionId, crate::model_list::Choice>,
    /// The agent whose terminal is shown although another one answers.
    pub peek: Option<SessionId>,
    /// The open model list.
    pub picker: Option<crate::model_list::Picker>,
    /// What each switch typed, by the stretch it began.
    pub got: HashMap<usize, String>,
    /// Stable identifier for this relay, preserved as the active agent changes.
    pub relay_id: Option<String>,
    /// The stretches in order; the last one is the agent that takes the composer.
    pub stretches: Vec<Stretch>,
    /// How many user turns each agent had seen when the chat last left it; a return is caught up from there.
    pub seen: HashMap<SessionId, usize>,
    /// The composer's text.
    pub draft: String,
    /// The message box, its menus and the cards above it.
    pub compose: crate::chat_compose::Compose,
    /// The slash commands and skills the active agent offers.
    pub commands: Vec<Command>,
    /// The to-do list the active agent last wrote, if any.
    pub todo: Option<Progress>,
    /// True while a read of the active agent's log runs.
    pub loading: bool,
    /// When the active agent's log was last read.
    pub loaded_at: Option<Instant>,
    /// A read has arrived since this chat last came on screen.
    pub read_shown: bool,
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
    /// Quoted replies and comments kept with each session's draft.
    pub quotes: HashMap<SessionId, crate::quotes::QuoteList>,
    /// Drafts parked before this session has a conversation id.
    pub parked_waiting: HashMap<SessionId, Vec<crate::parked::ParkedMessage>>,
    /// Whether the parked list is open above the message box.
    pub parked_open: bool,
    /// The parked message awaiting removal confirmation.
    pub parked_remove: Option<String>,
    /// A quote comment field has the keyboard focus.
    pub quote_comment_focused: bool,
    /// Pictures captured for a session while another session had the composer.
    pub snap_attachments: HashMap<SessionId, Vec<ChatAttachment>>,
    /// The image shown in the large view, if one is open.
    pub lightbox: Option<ChatLightbox>,
    /// Cached transcript image handles keyed by session, turn and image index.
    pub image_handles: HashMap<(SessionId, usize, usize), iced::widget::image::Handle>,
    /// Original bytes shared with image handles for cached transcript images.
    pub image_bytes: HashMap<(SessionId, usize, usize), std::sync::Arc<[u8]>>,
    /// Total number of images in the last log read, including images outside the loaded window.
    pub image_count_total: usize,
    /// First image index requested by the current scroll window.
    pub image_window_start: usize,
    /// Monotonic id for image picker and preview work.
    pub attachment_request: u64,
    /// What the thread keeps between frames.
    pub view: crate::chat_view_state::ViewState,
}

/// The turn and image index of each prepared image.
fn places(prepared: &[PreparedChatImage]) -> std::collections::HashSet<(usize, usize)> {
    prepared
        .iter()
        .map(|(turn, image, _, _)| (*turn, *image))
        .collect()
}

/// Forgets the bytes of every image that was not loaded.
fn drop_unloaded(turns: &mut [Turn], loaded: &std::collections::HashSet<(usize, usize)>) {
    for (turn_index, turn) in turns.iter_mut().enumerate() {
        for image_index in 0..turn.image_data.len() {
            if !loaded.contains(&(turn_index, image_index)) {
                turn.image_data[image_index] = std::sync::Arc::from([]);
            }
        }
    }
}

impl ChatState {
    /// Whether `read` holds only what this chat already shows. Its images outside the window are dropped first.
    pub(crate) fn holds(&self, read: &mut crate::chat_log::LogRead) -> bool {
        let Some(session) = self.active_session() else {
            return false;
        };
        let images: usize = read.turns.iter().map(|turn| turn.image_data.len()).sum();
        let loaded = places(&read.images);
        drop_unloaded(&mut read.turns, &loaded);
        let held = self
            .image_handles
            .keys()
            .filter(|(owner, _, _)| *owner == session)
            .count();
        self.read_shown
            && self.error.is_none()
            && self
                .stretches
                .last()
                .is_some_and(|stretch| stretch.turns == read.turns)
            && self.todo == read.todo
            && self.image_count_total == images
            && self.image_window_start == read.image_start
            && held == loaded.len()
            && loaded
                .iter()
                .all(|(turn, image)| self.image_handles.contains_key(&(session, *turn, *image)))
            && self.compose.background == read.background
            && self.compose.plan == read.plan
            && self.compose.logged == read.ask.clone().map(|ask| (session, ask))
    }

    /// The agent that takes the composer: the last stretch's session.
    pub fn active_session(&self) -> Option<SessionId> {
        self.stretches.last().map(|stretch| stretch.session)
    }

    /// Replaces the draft and what the box shows.
    pub fn set_draft(&mut self, text: &str) {
        self.draft = text.to_string();
        self.compose.set_text(text);
        self.compose.complete = None;
    }

    /// The last message of the person, when no reply came after it.
    pub fn stopped_message(&self) -> Option<String> {
        let turns = &self.stretches.last()?.turns;
        let last = turns.iter().rev().find(|turn| turn.role != "tool")?;
        (last.role == "user" && !last.text.trim().is_empty()).then(|| last.text.clone())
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

    /// Returns a retained decoded handle for one transcript image.
    pub fn image_handle(
        &self,
        session: SessionId,
        turn: usize,
        image: usize,
    ) -> Option<iced::widget::image::Handle> {
        self.image_handles.get(&(session, turn, image)).cloned()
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
            model: None,
        }];
        self.view = crate::chat_view_state::ViewState::default();
        self.hydrated = false;
        self.got.clear();
        self.choice = None;
        self.next = None;
        self.running.clear();
        self.peek = None;
        self.picker = None;
        self.relay_id = Some(format!("session-{}", session.0));
        self.seen.clear();
        self.todo = None;
        self.loaded_at = None;
        self.error = None;
        self.handover_file = None;
        self.attachments.clear();
        self.attachments = self.snap_attachments.remove(&session).unwrap_or_default();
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
        model: Option<String>,
    ) {
        for stretch in &mut self.stretches {
            if stretch.session == session && stretch.part.is_none() {
                stretch.part = Some(0);
            }
        }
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
            model,
        });
        self.todo = None;
        self.loaded_at = None;
        self.error = None;
        self.handover_file = None;
        self.attachments.clear();
        self.attachments = self.snap_attachments.remove(&session).unwrap_or_default();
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
        let count = turns
            .iter()
            .map(|turn| turn.image_data.len())
            .sum::<usize>();
        let prepared = prepare_chat_images(&turns, &HashMap::new());
        let start = count.saturating_sub(CHAT_IMAGE_CACHE_MAX);
        self.apply_prepared_read(session, turns, todo, prepared, start);
        true
    }

    /// Stores a log read and image handles prepared off the window thread.
    pub fn apply_prepared_read(
        &mut self,
        session: SessionId,
        turns: Vec<Turn>,
        todo: Option<Progress>,
        prepared: Vec<PreparedChatImage>,
        image_start: usize,
    ) {
        self.loading = false;
        if self.active_session() != Some(session) {
            return;
        }
        let image_count = turns.iter().map(|turn| turn.image_data.len()).sum();
        let loaded = places(&prepared);
        let mut turns = turns;
        drop_unloaded(&mut turns, &loaded);
        if let Some(stretch) = self.stretches.last_mut() {
            self.image_count_total = image_count;
            self.image_window_start = image_start;
            self.image_handles
                .retain(|(owner, _, _), _| *owner != session);
            self.image_bytes
                .retain(|(owner, _, _), _| *owner != session);
            for (turn_index, image_index, bytes, handle) in prepared {
                self.image_handles
                    .insert((session, turn_index, image_index), handle);
                self.image_bytes
                    .insert((session, turn_index, image_index), bytes);
            }
            stretch.turns = turns;
        }
        self.view.parse(&self.stretches);
        self.todo = todo;
        self.loaded_at = Some(Instant::now());
        self.error = None;
    }

    /// Returns cached transcript images for a worker to reuse when bytes are unchanged.
    pub fn image_cache(&self, session: SessionId) -> CachedChatImages {
        self.image_handles
            .iter()
            .filter(|((owner, _, _), _)| *owner == session)
            .filter_map(|((_, turn, image), handle)| {
                self.image_bytes
                    .get(&(session, *turn, *image))
                    .map(|bytes| {
                        (
                            (*turn, *image),
                            (std::sync::Arc::clone(bytes), handle.clone()),
                        )
                    })
            })
            .collect()
    }

    /// The name of the model `session` was last given by the chat, when the chat gave it one.
    pub fn model_name(&self, session: SessionId) -> Option<String> {
        let model = &self.running.get(&session)?.model;
        (!model.name.is_empty()).then(|| model.name.clone())
    }

    /// The number of user turns in the whole thread.
    pub fn user_turns(&self) -> usize {
        self.stretches
            .iter()
            .flat_map(|stretch| &stretch.turns)
            .filter(|turn| turn.role == "user")
            .count()
    }

    /// The thread from the first stretch to the last, with a divider before each switch.
    pub fn rows(&self) -> Vec<Row> {
        self.rows_from(0).map(ShownRow::owned).collect()
    }

    /// The rows from place `skip` on, borrowed from the log.
    fn rows_from(&self, skip: usize) -> impl Iterator<Item = ShownRow<'_>> {
        self.stretches
            .iter()
            .flat_map(|stretch| {
                let divider = stretch.divider.as_deref().map(Err);
                let turns = stretch.turns.iter().enumerate().map(Ok);
                divider
                    .into_iter()
                    .chain(turns)
                    .map(move |item| (stretch, item))
            })
            .skip(skip)
            .map(|(stretch, item)| match item {
                Err(divider) => ShownRow {
                    kind: RowKind::Divider,
                    who: "",
                    text: divider,
                    tool: None,
                    session: None,
                    turn_index: None,
                    images: Vec::new(),
                    image_indices: Vec::new(),
                    image_errors: &[],
                },
                Ok((turn_index, turn)) => self.row_at(stretch, turn_index, turn),
            })
    }

    fn row_at<'a>(
        &'a self,
        stretch: &'a Stretch,
        turn_index: usize,
        turn: &'a Turn,
    ) -> ShownRow<'a> {
        let (image_indices, images) = turn
            .image_data
            .iter()
            .enumerate()
            .filter_map(|(image_index, _)| {
                self.image_handles
                    .get(&(stretch.session, turn_index, image_index))
                    .cloned()
                    .map(|handle| (image_index, handle))
            })
            .unzip();
        let mut row = row_of(
            turn,
            stretch.kind,
            stretch.session,
            turn_index,
            image_indices,
            images,
        );
        if let Some(model) = stretch
            .model
            .as_deref()
            .filter(|_| row.kind == RowKind::Reply)
        {
            row.who = model;
        }
        row
    }

    /// How many rows [`rows`](Self::rows) would make, without building them.
    pub fn row_count(&self) -> usize {
        self.stretches
            .iter()
            .map(|stretch| usize::from(stretch.divider.is_some()) + stretch.turns.len())
            .sum()
    }

    /// The place in [`rows`](Self::rows) of the newest reply that says something.
    pub fn newest_reply(&self) -> Option<usize> {
        let total: usize = self
            .stretches
            .iter()
            .map(|stretch| usize::from(stretch.divider.is_some()) + stretch.turns.len())
            .sum();
        // From the end, so a long conversation costs nothing here.
        let from_end = self
            .stretches
            .iter()
            .rev()
            .flat_map(|stretch| {
                let turns = stretch.turns.iter().rev().map(Some);
                turns.chain(stretch.divider.iter().map(|_| None))
            })
            .position(|turn| {
                turn.is_some_and(|turn| {
                    !matches!(turn.role.as_str(), "user" | "notice" | "tool")
                        && !turn.text.is_empty()
                })
            })?;
        Some(total - 1 - from_end)
    }

    /// A row's text as the thread shows it folded; the newest reply is never folded.
    pub fn fold<'a>(&self, place: usize, text: &'a str) -> (&'a str, usize) {
        if self.newest_reply() == Some(place) {
            (text, 0)
        } else {
            self.view.fold(text)
        }
    }

    /// The thread's last rows, the most the view draws.
    pub fn visible_rows(&self) -> Vec<ShownRow<'_>> {
        self.rows_from(self.row_count().saturating_sub(ROWS_MAX))
            .collect()
    }

    /// The rows an agent has not seen, when it was in the chat before; None when it never was (it gets the whole chat).
    pub fn missed_rows(&self, session: SessionId) -> Option<Vec<Row>> {
        let seen = *self.seen.get(&session)?;
        let mut turn = 0usize;
        let mut missed = Vec::new();
        for row in self.rows() {
            if matches!(row.kind, RowKind::Divider | RowKind::Notice) {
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

/// Prepares at most the newest image handles, reusing an existing handle when its bytes match.
pub fn prepare_chat_images(turns: &[Turn], cached: &CachedChatImages) -> Vec<PreparedChatImage> {
    let count = turns
        .iter()
        .map(|turn| turn.image_data.len())
        .sum::<usize>();
    prepare_chat_image_window(turns, cached, count.saturating_sub(CHAT_IMAGE_CACHE_MAX))
}

/// Prepares the image window starting at a global image index, bounded by count and bytes.
pub fn prepare_chat_image_window(
    turns: &[Turn],
    cached: &CachedChatImages,
    start: usize,
) -> Vec<PreparedChatImage> {
    let images = turns
        .iter()
        .enumerate()
        .flat_map(|(turn_index, turn)| {
            turn.image_data
                .iter()
                .enumerate()
                .map(move |(image_index, bytes)| (turn_index, image_index, bytes))
        })
        .collect::<Vec<_>>();
    let mut out = Vec::new();
    let mut bytes_total = 0usize;
    for (turn_index, image_index, bytes) in images.into_iter().skip(start) {
        if out.len() >= CHAT_IMAGE_CACHE_MAX
            || bytes_total.saturating_add(bytes.len()) > CHAT_IMAGE_BYTES_MAX
        {
            break;
        }
        let handle = cached
            .get(&(turn_index, image_index))
            .filter(|(old, _)| old.as_ref() == bytes.as_ref())
            .map(|(_, handle)| handle.clone())
            .unwrap_or_else(|| transcript_image_handle(bytes));
        bytes_total = bytes_total.saturating_add(bytes.len());
        out.push((
            turn_index,
            image_index,
            std::sync::Arc::clone(bytes),
            handle,
        ));
    }
    out
}

/// Drops encoded bytes outside the worker-prepared window while preserving image indices.
pub fn retain_prepared_chat_images(turns: &mut [Turn], images: &[PreparedChatImage]) {
    let retained = images
        .iter()
        .map(|(turn, image, _, _)| (*turn, *image))
        .collect::<std::collections::HashSet<_>>();
    for (turn_index, turn) in turns.iter_mut().enumerate() {
        for (image_index, bytes) in turn.image_data.iter_mut().enumerate() {
            if !retained.contains(&(turn_index, image_index)) {
                *bytes = std::sync::Arc::from([]);
            }
        }
    }
}

fn transcript_image_handle(bytes: &std::sync::Arc<[u8]>) -> iced::widget::image::Handle {
    if let Ok(image) = image::load_from_memory(bytes) {
        let (width, height) = (image.width(), image.height());
        if width.max(height) > 1_600 {
            let resized = image.thumbnail(1_600, 1_600);
            let mut output = std::io::Cursor::new(Vec::new());
            if resized
                .write_to(&mut output, image::ImageFormat::Png)
                .is_ok()
            {
                return iced::widget::image::Handle::from_bytes(output.into_inner());
            }
        }
    }
    iced::widget::image::Handle::from_bytes(bytes::Bytes::from_owner(std::sync::Arc::clone(bytes)))
}

fn row_of<'a>(
    turn: &'a Turn,
    kind: Kind,
    session: SessionId,
    turn_index: usize,
    image_indices: Vec<usize>,
    images: Vec<iced::widget::image::Handle>,
) -> ShownRow<'a> {
    match turn.role.as_str() {
        "user" => ShownRow {
            kind: RowKind::User,
            who: "You",
            text: &turn.text,
            tool: turn.tool.as_deref(),
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_indices,
            image_errors: &turn.image_errors,
        },
        "notice" => ShownRow {
            kind: RowKind::Notice,
            who: "",
            text: &turn.text,
            tool: None,
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_indices,
            image_errors: &[],
        },
        "tool" => ShownRow {
            kind: RowKind::Tool,
            who: "Tool",
            text: &turn.text,
            tool: turn.tool.as_deref(),
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_indices,
            image_errors: &turn.image_errors,
        },
        _ => ShownRow {
            kind: RowKind::Reply,
            who: kind.label(),
            text: &turn.text,
            tool: turn.tool.as_deref(),
            session: Some(session),
            turn_index: Some(turn_index),
            images,
            image_indices,
            image_errors: &turn.image_errors,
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
            let asked = turn.text.split_once(crate::model_list::MESSAGE_MARK);
            if let Some((_, message)) = asked.filter(|_| part.is_none_or(|k| k == seen_handovers)) {
                let mut own = turn.clone();
                own.text = message.trim().to_string();
                out.push(own);
            }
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
