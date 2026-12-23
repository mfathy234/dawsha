//! The chat's thread: messages as formatted text, tool rows and their runs, day breaks, reply cards, find and the way
//! back to the latest row.

mod diagram;
mod edit;
mod message;
mod overlay;
mod summary;
mod tool;

use super::chat_turns;
use crate::app::chat_select::msg as select;
use crate::app::chat_view::comments::CommentMsg;
use crate::app::chat_view::{row_id, thread_id, turns_by_row, watchable, ChatViewMsg};
use crate::app::{App, Msg};
use crate::chat::{RowKind, ShownRow as ThreadRow};
use crate::chat_thread::{day_label, entries, worked, Entry};
use crate::turn_cards::TurnSummary;
use crate::ui::select_text::Selecting;
use crate::ui::{self, chat_rows, Ink, Look, Role};
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use iced::alignment::Alignment;
use iced::widget::{column, container, responsive, row, stack, Column, Space};
use iced::{Element, Length};
use std::collections::{HashMap, HashSet};

/// The thread's dialogs, over whatever layout is open: the session summary, a delete question and a large diagram.
pub(super) fn overlays<'a>(
    app: &'a App,
    palette: crate::theme::Palette,
) -> Option<Element<'a, Msg>> {
    let look = Look::new(palette);
    if let Some(shown) = &app.chat.view.summary {
        return Some(summary::dialog(shown, look));
    }
    if let Some((_, place)) = &app.chat.view.delete_comment {
        let answer = |yes| msg(ChatViewMsg::Comment(CommentMsg::DeleteAnswer(yes)));
        let question = ui::confirm(
            &look,
            ui::Verb::Delete,
            "comment",
            place,
            "and what it says will be removed.",
            answer(true),
            answer(false),
        );
        return Some(ui::modal(
            &look,
            iced::widget::space(),
            question,
            answer(false),
        ));
    }
    diagram::large(app, look)
}

fn msg(message: ChatViewMsg) -> Msg {
    Msg::ChatView(message)
}

/// Everything one draw of the thread looks up once.
struct Draw<'a> {
    app: &'a App,
    look: Look,
    rows: Vec<ThreadRow<'a>>,
    turns: Vec<Option<&'a Turn>>,
    /// How many rows are older than the ones drawn.
    skipped: usize,
    folder: Option<String>,
    cards: HashMap<usize, (SessionId, &'a TurnSummary)>,
    worked: HashMap<usize, String>,
    /// The bell's message, while its turn runs.
    watchable: Option<String>,
    /// Rows from here on were rewound or edited away.
    dim_from: Option<usize>,
    /// Several agents took turns in this chat, so each reply names its own.
    relay: bool,
    /// Numbers the row's text blocks as they are drawn.
    selecting: Selecting,
    /// The place of the newest reply, which is never folded.
    newest: Option<usize>,
    /// The width a message's tables may take.
    room: f32,
    /// The pane is low: the empty chat's words leave out their wide margin.
    low: bool,
}

/// Below this height the empty chat's wide margin would make it scroll.
const LOW: f32 = 200.0;

pub(super) fn thread<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    let session = app.chat.selected().unwrap_or(SessionId(0));
    let under = responsive(move |size| {
        // Layout runs after every pane is built, so the chat is chosen again here.
        app.chat.select(Some(session));
        let wide = super::chat::width(app);
        let draw = Draw {
            low: size.height < LOW,
            ..Draw::new(app, look)
        };
        let lines = draw.lines();
        // A short thread sits at the foot of the pane.
        let body = row![
            Space::new().height(Length::Fixed(size.height)),
            chat_rows::thread_column(wide, lines)
        ]
        .align_y(Alignment::End);
        let list = ui::layout::scroll_gutter(&look, thread_id(session), body, |viewport| {
            let below = viewport.content_bounds().height
                - viewport.absolute_offset().y
                - viewport.bounds().height;
            msg(ChatViewMsg::Scrolled {
                fraction: viewport.relative_offset().y,
                near: below < crate::chat_view_state::NEAR_BOTTOM,
            })
        });
        let holds = app.chat.view.select.focused;
        ui::select_area::select_area(list, thread_id(session), holds, select)
    });
    let mut layers = stack![under].width(Length::Fill).height(Length::Fill);
    if app.chat.view.scrolled_up {
        layers = layers.push(chat_rows::latest_pill(&look, msg(ChatViewMsg::Latest)));
    }
    if let Some(menu) = overlay::copy_menu(app, &look) {
        layers = layers.push(menu);
    }
    if let Some(bar) = overlay::find_bar(app, &look) {
        layers = layers.push(bar);
    }
    layers.into()
}

impl<'a> Draw<'a> {
    fn new(app: &'a App, look: Look) -> Self {
        let rows = app.chat.visible_rows();
        let turns = turns_by_row(app);
        let skipped = app.chat.row_count().saturating_sub(rows.len());
        let session = app.chat.active_session();
        let folder = session.and_then(|session| session_folder(app, session));
        let working = session.is_some_and(|s| crate::app::chat_view::working(app, s));
        Self {
            selecting: Selecting::new(app.chat.view.select.range(), &look),
            newest: app.chat.newest_reply(),
            // The pane's own edge and the scroll bar take a little of its width.
            room: chat_rows::column_width(super::chat::width(app) - ui::tokens::SP6),
            worked: worked(&turns, working),
            cards: cards_by_row(app),
            watchable: watchable(app),
            dim_from: dim_from(app, &turns),
            relay: app
                .chat
                .stretches
                .iter()
                .any(|stretch| stretch.divider.is_some()),
            app,
            look,
            rows,
            turns,
            skipped,
            folder,
            low: false,
        }
    }

    fn lines(&self) -> Element<'a, Msg> {
        let mut lines = Column::new()
            .spacing(ui::tokens::SP3)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: ui::tokens::SP5,
                bottom: ui::tokens::SP4,
                ..iced::Padding::ZERO
            });
        let sent = self.sent();
        if self.rows.is_empty() && sent.is_empty() {
            lines = lines.push(chat_rows::inset(self.empty()));
        }
        if self.skipped > 0 {
            let words = format!("{} earlier messages not shown", self.skipped);
            lines = lines.push(chat_rows::inset(ui::t(&self.look, Role::Body, words)));
        }
        if let Some(line) = super::rewind::tried_line(self.app, &self.look) {
            lines = lines.push(chat_rows::inset(line));
        }
        lines = self.entry_lines(lines);
        for message in sent {
            lines = lines.push(chat_rows::inset(message));
        }
        if let Some(working) = overlay::working_line(self) {
            lines = lines.push(chat_rows::inset(working));
        }
        lines.into()
    }

    /// A row's text as the thread shows it folded, as `ChatState::fold` answers without looking for the reply again.
    fn fold<'t>(&self, place: usize, text: &'t str) -> (&'t str, usize) {
        if self.newest == Some(place) {
            (text, 0)
        } else {
            crate::chat_thread::fold(text)
        }
    }

    /// What was just typed into the agent and is not in its log yet.
    fn sent(&self) -> Vec<Element<'a, Msg>> {
        let session = self.app.chat.active_session();
        let sent = self.app.chat.compose.sent.iter();
        sent.filter(|item| Some(item.session) == session)
            .map(|item| message::sending(&self.look, &item.text, item.at()))
            .collect()
    }

    /// The thread's entries, the runs of tool rows held tight together.
    fn entry_lines(&self, mut lines: Column<'a, Msg>) -> Column<'a, Msg> {
        let shown: HashSet<usize> = (self.skipped..self.skipped + self.rows.len()).collect();
        let mut tools = Column::new().spacing(1);
        let mut held = false;
        for entry in entries(&self.turns) {
            let part = self.entry(&entry, &shown);
            let Some((element, tool)) = part else {
                continue;
            };
            if tool {
                tools = tools.push(element);
                held = true;
                continue;
            }
            if held {
                lines = lines.push(std::mem::replace(&mut tools, Column::new().spacing(1)));
                held = false;
            }
            lines = lines.push(chat_rows::inset(element));
        }
        if held {
            lines = lines.push(tools);
        }
        lines
    }

    /// One entry's element, and whether it belongs to the tight run of tool rows.
    fn entry(&self, entry: &Entry, shown: &HashSet<usize>) -> Option<(Element<'a, Msg>, bool)> {
        match entry {
            Entry::Day(at) => {
                let label = day_label(*at, crate::services::now_millis());
                Some((chat_rows::day_line(&self.look, label), false))
            }
            Entry::Group { key, rows, label } => {
                if !rows.iter().any(|row| shown.contains(row)) {
                    return None;
                }
                let open = self.app.chat.view.open.contains(key);
                let toggle = msg(ChatViewMsg::Toggle(key.clone()));
                let head = chat_rows::group_line(&self.look, label.clone(), open, toggle);
                let Some(since) = self.app.chat.view.folded(key, open) else {
                    return Some((head, true));
                };
                let mut inner = Column::new().spacing(1);
                for place in rows.iter().filter(|row| shown.contains(row)) {
                    inner = inner.push(self.row(*place));
                }
                let inner = container(inner).padding(iced::Padding {
                    top: 1.0,
                    left: ui::tokens::SP3,
                    ..iced::Padding::ZERO
                });
                let inner = ui::fold::fold(inner, None, since, open);
                Some((column![head, inner].into(), true))
            }
            Entry::Row(place) => {
                let row = self.rows.get(place.checked_sub(self.skipped)?)?;
                let tool = row.kind == RowKind::Tool && row.tool.is_some();
                Some((self.row(*place), tool))
            }
        }
    }

    /// One row of the thread with what hangs under it: the rewind line above, the worked line and the reply card below.
    fn row(&self, place: usize) -> Element<'a, Msg> {
        let Some(row) = self.rows.get(place - self.skipped) else {
            return Space::new().into();
        };
        let turn = self.turns.get(place).copied().flatten();
        self.selecting.row(place);
        let mut body = Column::new().spacing(ui::tokens::SP3).width(Length::Fill);
        let mark = self.mark();
        if let Some(mark) = mark.filter(|_| self.dim_from == Some(place)) {
            body = body.push(super::rewind::mark_line(
                &self.look,
                mark.at,
                mark.paths.len(),
            ));
        }
        body = body.push(
            container(self.content(place, row, turn))
                .id(row_id(
                    self.app.chat.selected().unwrap_or(SessionId(0)),
                    place,
                ))
                .width(Length::Fill),
        );
        let card = self.cards.get(&place);
        let took = self.worked.get(&place);
        if let Some((session, summary)) = card {
            let folder = session_folder(self.app, *session).unwrap_or_default();
            let key = (*session, summary.key.clone());
            let card = chat_turns::card(self.app, &self.look, key, summary, &folder);
            body = body.push(card);
        }
        if let Some(took) = took {
            body = body.push(ui::line(
                &self.look,
                Role::Secondary,
                Ink::Text3,
                took.clone(),
            ));
        }
        body.into()
    }

    fn content(&self, place: usize, row: &ThreadRow, turn: Option<&Turn>) -> Element<'a, Msg> {
        if let (Some(call), RowKind::Tool) = (&row.tool, row.kind) {
            return tool::row(self, place, row, call);
        }
        let edit =
            self.app.turns.rewind.edit.as_ref().filter(|edit| {
                turn.is_some_and(|turn| turn.role == "user" && turn.id == edit.message)
            });
        if let Some(edit) = edit {
            return super::rewind::edit_box(&self.look, edit);
        }
        message::of(self, place, row, turn)
    }

    fn mark(&self) -> Option<&'a crate::turns_state::Mark> {
        let session = self.app.chat.active_session();
        self.app
            .turns
            .rewind
            .mark
            .as_ref()
            .filter(|mark| Some(mark.session) == session)
    }

    fn empty(&self) -> Element<'static, Msg> {
        let Some(kind) = self.app.chat.active_kind() else {
            return ui::empty_line(
                &self.look,
                "Start Claude Code, Codex or Antigravity to chat with it.",
            );
        };
        let project = self
            .folder
            .as_deref()
            .and_then(|folder| std::path::Path::new(folder).file_name())
            .map(|name| ui::isolate(&name.to_string_lossy()));
        let mut body = column![ui::t(
            &self.look,
            Role::SectionTitle,
            format!("Tell {} what to do", kind.label())
        )]
        .spacing(ui::tokens::SP1)
        .align_x(Alignment::Center);
        if let Some(project) = project {
            let words = format!("Working in {project}.");
            body = body.push(ui::tc(&self.look, Role::Body, Ink::Text2, words));
        }
        let above = if self.low { 0.0 } else { ui::tokens::SP7 };
        iced::widget::center_x(body)
            .padding([above, ui::tokens::SP6])
            .into()
    }
}

/// Everything from a rewound or edited message on is dimmed, until a newer message is sent.
fn dim_from(app: &App, turns: &[Option<&Turn>]) -> Option<usize> {
    let session = app.chat.active_session();
    let mark = app
        .turns
        .rewind
        .mark
        .as_ref()
        .filter(|mark| Some(mark.session) == session);
    let id = mark
        .map(|mark| mark.message.as_str())
        .or_else(|| app.turns.rewind.edit.as_ref().map(|e| e.message.as_str()))?;
    let from = turns
        .iter()
        .position(|turn| turn.is_some_and(|turn| turn.role == "user" && turn.id == id))?;
    let newer = mark.is_some()
        && turns
            .iter()
            .skip(from + 1)
            .flatten()
            .any(|turn| turn.role == "user" && turn.at > turns[from].and_then(|t| t.at));
    (!newer).then_some(from)
}

/// Each reply card by the place of its reply in the whole thread.
fn cards_by_row(app: &App) -> HashMap<usize, (SessionId, &TurnSummary)> {
    let mut cards = HashMap::new();
    let mut before = 0;
    for stretch in &app.chat.stretches {
        before += usize::from(stretch.divider.is_some());
        let list = app.turns.summaries.get(&(stretch.session, stretch.part));
        for summary in list.into_iter().flatten() {
            if summary.reply < stretch.turns.len() {
                cards.insert(before + summary.reply, (stretch.session, summary));
            }
        }
        before += stretch.turns.len();
    }
    cards
}

fn session_folder(app: &App, session: SessionId) -> Option<String> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
}
