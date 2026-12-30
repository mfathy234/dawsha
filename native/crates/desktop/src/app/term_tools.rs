//! The terminal tools' messages: the Reading view, the outline, block jumps, the block menu, sending output to
//! another session, the session summary and inline images.

use super::files::term_paths::{self, PathAct};
pub use super::term_decode::{pixels, Decoded};
use super::{position, App, Msg};
use crate::pane::Pane;
use crate::selection::{Point, Selection};
use crate::term_blocks::{self, BlockKind};
use crate::term_state::{Cache, Open, Summary, Want};
use crate::theme::PANE_PAD;
use dawsha_core::ids::SessionId;
use dawsha_core::message::{
    window_features, HistoryRow, Message, FEATURES, FEATURE_ACCOUNTS, FEATURE_CLEAR_HISTORY,
    FEATURE_COLORS, PASTES,
};
use iced::widget::operation;
use iced::Task;
use std::time::{Duration, Instant};

/// A Tail request made for the history carries this bit, so it is not taken for an agent's.
const TAIL_REQUEST: u64 = 1 << 63;
const TAIL_ROWS: u32 = 2_000;
const READ_BACK_SCREENS: u32 = 3;
const FLASH: Duration = Duration::from_millis(700);
const STALE: Duration = Duration::from_secs(2);
pub const SUMMARY_PAGE: usize = 50;

#[derive(Debug, Clone)]
pub enum TermMsg {
    ToggleReading,
    Close,
    FoldAll(bool),
    Fold(usize),
    SendFailure(usize),
    ToggleOutline,
    Query(String),
    Jump(usize),
    Enter,
    JumpBlock(i8),
    RightPress(usize),
    /// A file path in a terminal was clicked: the folder it was found in, and the path.
    LinkClick(String, crate::file_links::FileRef),
    /// A choice of the path menu.
    Path(String, crate::file_links::FileRef, PathAct),
    Copy,
    CopyMarkdown,
    CopyImage,
    Shot(iced::window::Screenshot),
    Ask,
    SelectBlock,
    CopyBlock,
    Choose(u64),
    OpenFile,
    SearchFiles,
    ShowRow(usize, usize),
    ToggleSummary,
    SummaryEarlier,
    SummaryRead(SessionId, Result<Vec<dawsha_chat::Turn>, String>),
    Decoded(SessionId, u32, Option<Decoded>),
    FlashDone,
    Find(super::term_find::FindMsg),
    JumpPrompt(i8),
    CopyReply,
    CopyPrompt,
    ReplyRead(SessionId, Option<String>),
}

pub fn reading_id() -> iced::widget::Id {
    iced::widget::Id::new("term-reading")
}

pub fn outline_id() -> iced::widget::Id {
    iced::widget::Id::new("term-outline")
}

fn send(message: TermMsg) -> Task<Msg> {
    Task::done(Msg::Term(message))
}

fn focused(app: &App) -> Option<(SessionId, &Pane)> {
    let pane = app.panes.get(app.focused)?;
    Some((pane.snapshot.session, pane))
}

fn pane_of(app: &App, session: SessionId) -> Option<&Pane> {
    position(app, session).and_then(|i| app.panes.get(i))
}

/// A colour as 0xRRGGBB.
fn packed(color: iced::Color) -> u32 {
    let [r, g, b, _] = color.into_rgba8();
    u32::from_be_bytes([0, r, g, b])
}

/// Tells the supervisor what this window reads, once per connection and again when a cell or the setting changes.
pub(super) fn sync(app: &mut App) {
    let current = app.link.as_ref().is_some_and(|link| link.current_protocol);
    if !current {
        app.term.told = None;
        app.term.rich = false;
        app.term.pastes = false;
        app.term.colors = false;
        app.own.can = false;
        app.term.colors_told = None;
        return;
    }
    let images = app.settings.terminal_text.images;
    let (w, h) = app.cell();
    let want = (images, w.round() as u16, h.round() as u16);
    super::term_find::refresh(app);
    if app.term.told != Some(want) {
        app.term.told = Some(want);
        if !images {
            app.term.pictures.clear();
        }
        app.send(window_features(want.0, want.1, want.2));
    }
    let terminal = crate::theme::palette_of(&app.settings).terminal;
    let colors = (packed(terminal.foreground), packed(terminal.background));
    if app.term.colors && app.term.colors_told != Some(colors) {
        app.term.colors_told = Some(colors);
        app.send(Message::TerminalColors {
            text: colors.0,
            ground: colors.1,
        });
    }
    // The bars follow the view while it is scrolled back.
    let stale = focused(app)
        .filter(|(session, pane)| {
            pane.offset > 0
                && app
                    .term
                    .cache
                    .get(session)
                    .is_none_or(|c| c.offset != pane.offset)
                && !app.term.pending.values().any(|(s, _)| s == session)
        })
        .map(|(session, _)| session);
    if let Some(session) = stale {
        ask(app, session, Want::Bars);
    }
}

/// Asks for a session's history; the answer does `want`.
pub(super) fn ask(app: &mut App, session: SessionId, want: Want) {
    // A refresh never replaces what is being read, nor a question still waiting for its answer.
    let reading = matches!(
        &app.term.open,
        Some((s, Open::Reading { .. } | Open::Outline { .. })) if *s == session
    );
    let waiting = app.term.pending.values().any(|(s, _)| *s == session);
    if want == Want::Bars && (reading || waiting) {
        return;
    }
    app.term.request = app.term.request.wrapping_add(1) & !TAIL_REQUEST;
    let request = app.term.request;
    app.term.pending.retain(|_, (s, _)| *s != session);
    app.term.pending.insert(request, (session, want));
    let message = if app.term.rich {
        Message::ReadHistory { session, request }
    } else {
        // A supervisor from before the history message still gives plain rows.
        Message::ReadTail {
            session,
            lines: TAIL_ROWS,
            request: request | TAIL_REQUEST,
        }
    };
    app.send(message);
}

/// Takes the supervisor's messages meant for the terminal tools; returns the others.
pub(super) fn take(app: &mut App, message: Message, tasks: &mut Vec<Task<Msg>>) -> Option<Message> {
    match message {
        Message::Welcome { generation } if generation & FEATURES != 0 => {
            app.term.rich = true;
            app.term.can_clear = generation & FEATURE_CLEAR_HISTORY != 0;
            app.term.pastes = generation & PASTES != 0;
            app.term.colors = generation & FEATURE_COLORS != 0;
            app.own.can = generation & FEATURE_ACCOUNTS != 0;
        }
        Message::Image {
            session,
            id,
            picture,
        } => {
            if app.settings.terminal_text.images {
                tasks.push(super::term_decode::decode(session, id, picture));
            }
        }
        Message::History {
            request,
            screen_top,
            offset,
            rows,
        } if app.term.pending.contains_key(&request) => {
            if let Some((session, want)) = app.term.pending.remove(&request) {
                tasks.push(arrived(
                    app,
                    session,
                    want,
                    rows,
                    screen_top as usize,
                    offset,
                ));
            }
        }
        Message::Tail { request, text } if super::live_tail::is_answer(request) => {
            super::live_tail::arrived(app, request, &text);
        }
        Message::Tail { request, text } if request & TAIL_REQUEST != 0 => {
            if let Some((session, want)) = app.term.pending.remove(&(request & !TAIL_REQUEST)) {
                let (rows, screen_top, offset) = from_tail(app, session, &text);
                tasks.push(arrived(app, session, want, rows, screen_top, offset));
            }
        }
        other => return Some(other),
    }
    None
}

fn from_tail(app: &App, session: SessionId, text: &str) -> (Vec<HistoryRow>, usize, u32) {
    let rows: Vec<HistoryRow> = text
        .split('\n')
        .map(|line| HistoryRow {
            text: line.to_string(),
            ..HistoryRow::default()
        })
        .collect();
    let (screen, offset) = pane_of(app, session).map_or((0, 0), |pane| {
        let mut screen = pane.snapshot.lines.len();
        while screen > 0 && pane.snapshot.lines[screen - 1].is_empty() {
            screen -= 1;
        }
        (screen, pane.offset)
    });
    // Scrolled back, the snapshot shows older rows, so the screen is taken as full.
    let screen = if offset == 0 {
        screen
    } else {
        pane_of(app, session).map_or(0, |p| usize::from(p.snapshot.rows))
    };
    let top = rows.len().saturating_sub(screen);
    (rows, top, offset)
}

fn arrived(
    app: &mut App,
    session: SessionId,
    want: Want,
    rows: Vec<HistoryRow>,
    screen_top: usize,
    offset: u32,
) -> Task<Msg> {
    // The answer knows how far the view is scrolled; output moves it without saying so.
    if let Some(i) = position(app, session) {
        app.panes[i].offset = offset;
    }
    let Some(pane) = pane_of(app, session) else {
        return Task::none();
    };
    let running = pane.activity == Some(dawsha_status::rules::RuleState::Working);
    let blocks = term_blocks::parse(&rows, pane.kind, running);
    let copy = match want {
        Want::Export | Want::Handoff(_) => rows.clone(),
        _ => Vec::new(),
    };
    let cache = Cache {
        rows,
        blocks,
        screen_top,
        offset,
        at: Instant::now(),
    };
    let top = cache.top(offset);
    app.term.parse(session, cache);
    super::term_find::arrived(app, session);
    let at_row = |row: usize| {
        let blocks = app.term.blocks(session);
        term_blocks::at_row(blocks, top + row).filter(|&i| top + row <= blocks[i].end)
    };
    match want {
        Want::Bars => Task::none(),
        Want::Export => super::pane_menu_transcript::export(app, session, &copy),
        Want::Handoff(launcher) => {
            super::pane_menu_transcript::handoff(app, session, launcher, &copy)
        }
        Want::Find => super::term_find::reveal(app, session),
        Want::CopyReply => super::term_copy::screen_reply(app, session),
        Want::Prompt(direction) => {
            let target = super::term_copy::prompt_row(app.term.blocks(session), top, direction);
            match target {
                Some(row) => show_row(app, session, row, row, row),
                None if direction > 0 => scroll_to(app, session, 0),
                None => Task::none(),
            }
        }
        Want::Reading => {
            let unfolded = app
                .term
                .blocks(session)
                .iter()
                .enumerate()
                .filter(|(_, b)| b.diff)
                .map(|(i, _)| i)
                .collect();
            app.term.open = Some((session, Open::Reading { unfolded }));
            operation::snap_to_end(reading_id())
        }
        Want::Outline => {
            let count = term_blocks::outline(app.term.blocks(session), "").len();
            app.term.open = Some((
                session,
                Open::Outline {
                    query: String::new(),
                    index: count.saturating_sub(1),
                },
            ));
            operation::focus(outline_id())
        }
        Want::Jump(direction) => {
            let target = term_blocks::step(app.term.blocks(session), top, direction)
                .map(|b| (b.start, b.end));
            match target {
                Some((start, end)) => show_row(app, session, start, start, end),
                None if direction > 0 => scroll_to(app, session, 0),
                None => Task::none(),
            }
        }
        Want::Menu(row) => {
            let block =
                at_row(row).filter(|&i| app.term.blocks(session)[i].kind != BlockKind::Prompt);
            if let Some((s, Open::Menu { block: slot, .. })) = app.term.open.as_mut() {
                if *s == session {
                    *slot = block;
                }
            }
            Task::none()
        }
        Want::Select(row) => {
            if let Some(index) = at_row(row) {
                select_block(app, session, index, true);
            }
            Task::none()
        }
    }
}

/// Selects the rows of a block that are on screen.
fn select_block(app: &mut App, session: SessionId, index: usize, tall_only: bool) {
    let Some(i) = position(app, session) else {
        return;
    };
    let Some(cache) = app.term.cache.get(&session) else {
        return;
    };
    let Some(block) = cache.blocks.get(index) else {
        return;
    };
    let top = cache.top(app.panes[i].offset);
    let rows = usize::from(app.panes[i].snapshot.rows);
    let selectable = block.kind != BlockKind::Prompt && (!tall_only || block.end > block.start);
    if !selectable || block.end < top || block.start >= top + rows {
        return;
    }
    let first = Point {
        row: block.start.saturating_sub(top),
        col: 0,
    };
    let last = Point {
        row: (block.end - top).min(rows.saturating_sub(1)),
        col: usize::from(app.panes[i].snapshot.cols),
    };
    app.panes[i].selection = Some(Selection::new(first).extended(last));
}

/// Scrolls a session so `offset` rows of history are above the live screen's bottom.
pub(super) fn scroll_to(app: &mut App, session: SessionId, offset: u32) -> Task<Msg> {
    let now = pane_of(app, session).map_or(0, |p| p.offset);
    let delta = i64::from(offset) - i64::from(now);
    let lines = if offset == 0 {
        // All the way down, however far output has moved the view since.
        i32::MIN / 2
    } else {
        i32::try_from(delta).unwrap_or(0)
    };
    if lines != 0 && (offset != 0 || now != 0) {
        if let Some(i) = position(app, session) {
            app.panes[i].selection = None;
        }
        app.send(Message::Scroll { session, lines });
    }
    Task::none()
}

/// Brings history row `row` to the top of the view and tints rows `from..=to` for a moment.
fn show_row(app: &mut App, session: SessionId, row: usize, from: usize, to: usize) -> Task<Msg> {
    let Some(cache) = app.term.cache.get(&session) else {
        return Task::none();
    };
    let offset = u32::try_from(cache.screen_top.saturating_sub(row)).unwrap_or(u32::MAX);
    app.term.flash = Some((session, from, to));
    let scroll = scroll_to(app, session, offset);
    Task::batch([
        scroll,
        crate::work::perform(tokio::time::sleep(FLASH), |()| {
            Msg::Term(TermMsg::FlashDone)
        }),
    ])
}

/// The view moved: the Reading view opens a long way back, when the wheel took it there.
pub(super) fn scrolled(app: &mut App, session: SessionId, offset: u32) {
    if offset == 0 {
        app.term.read_once.remove(&session);
        return;
    }
    let Some(rows) = pane_of(app, session).map(|p| u32::from(p.snapshot.rows)) else {
        return;
    };
    if app.settings.terminal_text.reading_on_scroll
        && app.term.wheeled_back == Some(session)
        && offset > rows.saturating_mul(READ_BACK_SCREENS)
        && app.term.open.is_none()
        && app.term.read_once.insert(session)
    {
        ask(app, session, Want::Reading);
    }
}

/// Closes what is open and, when it was scrolled back, returns the terminal to the live screen.
pub(super) fn close(app: &mut App) -> Task<Msg> {
    match app.term.open.take() {
        Some((session, Open::Reading { .. })) => scroll_to(app, session, 0),
        _ => Task::none(),
    }
}

/// The text of the focused pane's selection, in reading order.
pub fn selected_text(app: &App) -> Option<String> {
    let pane = app.panes.get(app.focused)?;
    let text = pane.selected_text(pane.selection?);
    (!text.is_empty()).then_some(text)
}

pub(super) fn block_text(
    app: &App,
    session: SessionId,
    index: usize,
    output: bool,
) -> Option<String> {
    let kind = pane_of(app, session)?.kind;
    let cache = app.term.cache.get(&session)?;
    let block = cache.blocks.get(index)?;
    let printed = output.then(|| term_blocks::output_of(&cache.rows, block, kind));
    Some(
        printed
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| term_blocks::text_of(&cache.rows, block, kind)),
    )
}

/// The sessions that can receive output from `from`.
pub fn receivers(app: &App, from: SessionId) -> Vec<(u64, String)> {
    app.panes
        .iter()
        .filter(|p| p.snapshot.session != from && !p.ended())
        .map(|p| (p.snapshot.session.0, p.name.clone()))
        .collect()
}

fn pick(app: &mut App, from: SessionId, label: &'static str, text: String) -> Task<Msg> {
    let open = receivers(app, from);
    match open.as_slice() {
        [] => {
            app.status = "No session is open.".into();
            app.term.open = None;
            Task::none()
        }
        [(only, _)] => {
            let only = *only;
            app.term.open = Some((from, Open::Pick { label, text }));
            send(TermMsg::Choose(only))
        }
        _ => {
            app.term.open = Some((from, Open::Pick { label, text }));
            Task::none()
        }
    }
}

fn deliver(app: &mut App, to: SessionId, text: String) {
    app.term.open = None;
    if let Some(why) = super::agent_send::refusal(app, to) {
        app.status = why;
        return;
    }
    app.send(Message::PasteText { session: to, text });
    if let Some(i) = position(app, to) {
        app.focused = i;
    }
}

fn send_failure(app: &mut App, session: SessionId, index: usize) -> Task<Msg> {
    let Some(text) = block_text(app, session, index, false) else {
        return Task::none();
    };
    let Some(block) = app.term.blocks(session).get(index) else {
        return Task::none();
    };
    let message = term_blocks::failure_message(block, &text);
    pick(app, session, "Send the failure to", message)
}

pub(super) fn update(app: &mut App, message: TermMsg) -> Task<Msg> {
    let open_session = app.term.open.as_ref().map(|(s, _)| *s);
    match message {
        TermMsg::ToggleReading | TermMsg::ToggleOutline => {
            let Some((session, _)) = focused(app) else {
                return Task::none();
            };
            let reading = matches!(message, TermMsg::ToggleReading);
            let was = matches!(
                (&app.term.open, reading),
                (Some((_, Open::Reading { .. })), true) | (Some((_, Open::Outline { .. })), false)
            );
            let closed = close(app);
            if !was {
                ask(
                    app,
                    session,
                    if reading {
                        Want::Reading
                    } else {
                        Want::Outline
                    },
                );
            }
            closed
        }
        TermMsg::Close => close(app),
        TermMsg::FoldAll(open) => {
            if let Some((session, Open::Reading { unfolded })) = app.term.open.as_mut() {
                let blocks = app.term.cache.get(session).map_or(0, |c| c.blocks.len());
                *unfolded = if open {
                    (0..blocks).collect()
                } else {
                    Default::default()
                };
            }
            Task::none()
        }
        TermMsg::Fold(index) => {
            if let Some((_, Open::Reading { unfolded })) = app.term.open.as_mut() {
                if !unfolded.remove(&index) {
                    unfolded.insert(index);
                }
            }
            Task::none()
        }
        TermMsg::SendFailure(index) => {
            open_session.map_or_else(Task::none, |session| send_failure(app, session, index))
        }
        TermMsg::Query(text) => {
            if let Some((session, Open::Outline { query, index })) = app.term.open.as_mut() {
                let blocks = app.term.cache.get(session).map_or(&[][..], |c| &c.blocks);
                *index = term_blocks::outline(blocks, &text).len().saturating_sub(1);
                *query = text;
            }
            Task::none()
        }
        TermMsg::Enter => {
            let Some((_, Open::Outline { index, .. })) = app.term.open.as_ref() else {
                return Task::none();
            };
            send(TermMsg::Jump(*index))
        }
        TermMsg::Jump(at) => {
            let Some((session, Open::Outline { query, .. })) = app.term.open.take() else {
                return Task::none();
            };
            let blocks = app.term.blocks(session);
            let Some(entry) = term_blocks::outline(blocks, &query).into_iter().nth(at) else {
                return Task::none();
            };
            let end = if entry.error {
                entry.row
            } else {
                blocks[entry.block].end
            };
            show_row(app, session, entry.row.saturating_sub(1), entry.row, end)
        }
        TermMsg::JumpBlock(direction) => {
            if let Some((session, _)) = focused(app) {
                ask(app, session, Want::Jump(direction));
            }
            Task::none()
        }
        TermMsg::ShowRow(row, end) => focused(app)
            .map(|(s, _)| s)
            .map_or_else(Task::none, |s| show_row(app, s, row, row, end)),
        TermMsg::RightPress(i) => {
            let Some(pane) = app.panes.get(i) else {
                return Task::none();
            };
            let session = pane.snapshot.session;
            app.focused = i;
            let at = app.term.pointer.get();
            app.term.origin =
                iced::Point::new(app.cursor_position.x - at.x, app.cursor_position.y - at.y);
            if let Some((folder, file)) = term_paths::under_pointer(app, i) {
                app.term.open = Some((session, Open::Path { at, folder, file }));
                return Task::none();
            }
            app.term.open = Some((session, Open::Menu { at, block: None }));
            let cell = app
                .panes
                .get(i)
                .map_or_else(|| app.cell(), |p| app.pane_cell(p));
            let skip = super::rows_window(app, i).0;
            let row = ((at.y - PANE_PAD) / cell.1).max(0.0) as usize + skip;
            ask(app, session, Want::Menu(row));
            Task::none()
        }
        TermMsg::LinkClick(folder, file) => term_paths::click(app, folder, file),
        TermMsg::Path(folder, file, act) => {
            app.term.open = None;
            term_paths::choose(app, folder, file, act)
        }
        TermMsg::Copy => {
            app.term.open = None;
            match selected_text(app) {
                Some(text) => super::clips::copied(app, text),
                None => Task::none(),
            }
        }
        TermMsg::CopyMarkdown => {
            app.term.open = None;
            match selected_text(app) {
                Some(text) => super::clips::copied(app, format!("```\n{}\n```", text.trim_end())),
                None => Task::none(),
            }
        }
        TermMsg::CopyBlock | TermMsg::SelectBlock => {
            let Some((session, Open::Menu { block: Some(i), .. })) = app.term.open.take() else {
                return Task::none();
            };
            if matches!(message, TermMsg::SelectBlock) {
                select_block(app, session, i, false);
                return Task::none();
            }
            let text = block_text(app, session, i, true);
            match (text, app.term.blocks(session).get(i)) {
                (Some(text), Some(block)) => {
                    let markdown = term_blocks::markdown(block, &text);
                    super::clips::copied(app, markdown)
                }
                _ => Task::none(),
            }
        }
        TermMsg::Ask => {
            let Some(text) = selected_text(app) else {
                return Task::none();
            };
            let Some((session, _)) = focused(app) else {
                return Task::none();
            };
            let text = format!(
                "Here is output from another session:\n\n{}\n",
                term_blocks::quote(&text)
            );
            pick(app, session, "Ask another session", text)
        }
        TermMsg::Choose(to) => {
            let Some((_, Open::Pick { text, .. })) = app.term.open.take() else {
                return Task::none();
            };
            deliver(app, SessionId(to), text);
            Task::none()
        }
        TermMsg::CopyImage => {
            app.term.open = None;
            app.term.shot = selection_rect(app);
            if app.term.shot.is_none() {
                return Task::none();
            }
            iced::window::latest().then(|id| match id {
                Some(id) => iced::window::screenshot(id).map(|shot| Msg::Term(TermMsg::Shot(shot))),
                None => Task::none(),
            })
        }
        TermMsg::Shot(shot) => {
            app.status = copy_shot(app.term.shot.take(), &shot)
                .map_or_else(|why| why, |()| "Copied as an image".into());
            Task::none()
        }
        TermMsg::OpenFile => {
            let folder = focused(app).and_then(|(_, p)| p.launch.as_ref().map(|l| l.cwd.clone()));
            match (
                folder,
                selected_text(app).and_then(|text| crate::file_links::first_ref(&text)),
            ) {
                (Some(folder), Some(file)) => super::files::open_file_link(app, folder, file),
                _ => Task::none(),
            }
        }
        TermMsg::SearchFiles => {
            let Some(text) = selected_text(app) else {
                return Task::none();
            };
            let first = text.trim().lines().next().unwrap_or_default().to_string();
            app.status = "Copied the text. Paste it into Search.".into();
            Task::batch([
                iced::clipboard::write(first),
                Task::done(Msg::Files(crate::files_ui::FilesMsg::SetMode(
                    crate::files_ui::FilesMode::Search,
                ))),
            ])
        }
        TermMsg::ToggleSummary => summary(app),
        TermMsg::SummaryEarlier => {
            if let Some((_, Open::Summary { shown, .. })) = app.term.open.as_mut() {
                *shown += SUMMARY_PAGE;
            }
            Task::none()
        }
        TermMsg::SummaryRead(session, result) => {
            if let Some((s, Open::Summary { state, .. })) = app.term.open.as_mut() {
                if *s == session {
                    *state = match result {
                        Ok(turns) => {
                            let turns = crate::session_summary::build(&turns);
                            if turns.is_empty() {
                                Summary::Note("Nothing to summarise yet.")
                            } else {
                                Summary::Turns(turns)
                            }
                        }
                        Err(_) => Summary::Note("Could not read this session."),
                    };
                }
            }
            Task::none()
        }
        TermMsg::Decoded(session, id, decoded) => {
            if let Some(image) = decoded
                .filter(|_| app.settings.terminal_text.images && position(app, session).is_some())
            {
                app.term
                    .pictures
                    .entry(session)
                    .or_default()
                    .add(image.picture(id));
            }
            Task::none()
        }
        TermMsg::Find(message) => super::term_find::update(app, message),
        TermMsg::JumpPrompt(direction) => {
            if let Some((session, _)) = focused(app) {
                ask(app, session, Want::Prompt(direction));
            }
            Task::none()
        }
        TermMsg::CopyReply => super::term_copy::reply(app),
        TermMsg::CopyPrompt => super::term_copy::prompt(app),
        TermMsg::ReplyRead(session, text) => super::term_copy::reply_read(app, session, text),
        TermMsg::FlashDone => {
            app.term.flash = None;
            Task::none()
        }
    }
}

fn summary(app: &mut App) -> Task<Msg> {
    let Some((session, pane)) = focused(app) else {
        return Task::none();
    };
    if matches!(app.term.open, Some((_, Open::Summary { .. }))) {
        app.term.open = None;
        return Task::none();
    }
    let request = super::session::request_for(pane);
    let state = if request.is_some() {
        Summary::Loading
    } else {
        Summary::Note("This session has no log yet. Send a message and the summary will fill in.")
    };
    app.term.open = Some((
        session,
        Open::Summary {
            state,
            shown: SUMMARY_PAGE,
        },
    ));
    let homes = app.locations.sessions.clone();
    match request {
        Some(request) => crate::work::perform(
            async move {
                crate::chat_log::read_log(homes.as_ref(), Some(request), None).map(|log| log.turns)
            },
            move |result| Msg::Term(TermMsg::SummaryRead(session, result)),
        ),
        None => Task::none(),
    }
}

/// Where the selected rows are in the window.
fn selection_rect(app: &App) -> Option<iced::Rectangle> {
    let pane = app.panes.get(app.focused)?;
    let (start, end) = pane.selection?.ordered();
    let (w, h) = app.pane_cell(pane);
    Some(iced::Rectangle {
        x: app.term.origin.x + PANE_PAD,
        y: app.term.origin.y
            + PANE_PAD
            + start
                .row
                .saturating_sub(super::rows_window(app, app.focused).0) as f32
                * h,
        width: f32::from(pane.snapshot.cols) * w,
        height: (end.row - start.row + 1) as f32 * h,
    })
}

fn copy_shot(rect: Option<iced::Rectangle>, shot: &iced::window::Screenshot) -> Result<(), String> {
    let failed = || "Could not copy the image.".to_string();
    let rect = rect.ok_or_else(failed)?;
    let scale = shot.scale_factor;
    let within = |v: f32, most: u32| ((v * scale).max(0.0) as u32).min(most);
    let (full_w, full_h) = (shot.size.width, shot.size.height);
    let (x, y) = (within(rect.x, full_w), within(rect.y, full_h));
    let width = within(rect.width, full_w - x);
    let height = within(rect.height, full_h - y);
    if width == 0 || height == 0 {
        return Err(failed());
    }
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for row in y..y + height {
        let from = (row * full_w + x) as usize * 4;
        pixels.extend_from_slice(
            shot.rgba
                .get(from..from + width as usize * 4)
                .ok_or_else(failed)?,
        );
    }
    let mut clipboard = arboard::Clipboard::new().map_err(|_| failed())?;
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: pixels.into(),
        })
        .map_err(|_| failed())
}

/// Whether the cache is too old to read a line's time from.
pub(super) fn hover_left_edge(app: &mut App, session: SessionId) {
    let stale = app
        .term
        .cache
        .get(&session)
        .is_none_or(|c| c.at.elapsed() > STALE);
    if stale && !app.term.pending.values().any(|(s, _)| *s == session) {
        ask(app, session, Want::Bars);
    }
}
