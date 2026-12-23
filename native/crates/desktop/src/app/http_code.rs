//! The body and script editors: the text each holds, its keys, pointer, find and variable hover.

use super::{HttpMsg, HttpPage, HttpState, RequestSection};
use crate::app::files::editor_keys::{edit_key, typed_text, KeyDone, Surface};
use crate::app::{App, Msg};
use crate::ui::code_editor::Event;
use dawsha_editor::{FindOptions, IndentRules, Selection, Selections};
use iced::keyboard::{self, key::Named, Key};
use iced::{Point, Task};

#[path = "http_code_field.rs"]
mod field;
pub use field::CodeField;
#[path = "http_code_pointer.rs"]
mod pointer;
use pointer::{hover, pointer};

/// One of the code editors of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeSlot {
    Body,
    Query,
    Variables,
    Script,
}

/// Where the card of a hovered variable hangs.
#[derive(Debug, Clone, PartialEq)]
pub enum CardAt {
    /// Under the field with this name.
    Field(String),
    /// Beside the row whose corner is `at`.
    Editor { slot: CodeSlot, at: Point, row: f32 },
}

/// What the editors keep besides their text.
#[derive(Debug, Clone, Default)]
pub struct CodeState {
    /// The editor the keys go to, with the name of its text then.
    focus: Option<(CodeSlot, String)>,
    drag: Option<usize>,
    /// The editor whose find bar is open.
    pub find: Option<CodeSlot>,
    pub query: String,
    /// Where the hovered variable's card stands; absent for the chips under the address.
    pub card_at: Option<CardAt>,
    pending: Option<(String, CardAt)>,
    seq: u64,
}

impl CodeState {
    /// The editors left the screen or are about to.
    pub(super) fn leave(&mut self) {
        self.focus = None;
        self.drag = None;
        self.find = None;
        self.pending = None;
    }
}

/// What the pointer, the find bar and the clipboard ask of the editors.
#[derive(Debug, Clone)]
pub enum CodeMsg {
    Pointer(CodeSlot, Event),
    Pasted(CodeSlot, String, String),
    Find(String),
    FindStep(bool),
    FindClose,
    /// The pointer is on a variable, or left one.
    Hover(Option<(String, CardAt)>),
    HoverDue(u64),
    /// The pointer is on the card.
    OnCard(bool),
}

impl CodeMsg {
    pub(super) fn changes_text(&self) -> bool {
        matches!(self, Self::Pasted(..))
    }
}

/// Messages after which the focused editor may not be on screen.
pub(super) fn leaves_editor(message: &HttpMsg) -> bool {
    matches!(
        message,
        HttpMsg::Navigate(_)
            | HttpMsg::SetRequestSection(_)
            | HttpMsg::SetSectionData(_)
            | HttpMsg::ScriptPhase(_)
            | HttpMsg::ActivateRequest(_)
            | HttpMsg::SelectRequest(_)
            | HttpMsg::SelectRequestInCollection(..)
            | HttpMsg::AddRequest
            | HttpMsg::CloseRequest(_)
            | HttpMsg::Tree(_)
    )
}

pub fn find_id() -> iced::widget::Id {
    iced::widget::Id::new("http-code-find")
}

pub fn field(state: &HttpState, slot: CodeSlot) -> &CodeField {
    match slot {
        CodeSlot::Body => &state.body_editor,
        CodeSlot::Query => &state.graphql_editor,
        CodeSlot::Variables => &state.graphql_variables_editor,
        CodeSlot::Script => &state.script_editor,
    }
}

fn field_mut(state: &mut HttpState, slot: CodeSlot) -> &mut CodeField {
    match slot {
        CodeSlot::Body => &mut state.body_editor,
        CodeSlot::Query => &mut state.graphql_editor,
        CodeSlot::Variables => &mut state.graphql_variables_editor,
        CodeSlot::Script => &mut state.script_editor,
    }
}

/// The editor that has the keys, while its text is still the one that took them.
pub fn focused(state: &HttpState) -> Option<CodeSlot> {
    let (slot, key) = state.code.focus.as_ref()?;
    let shown = match slot {
        CodeSlot::Script => state.request_tab == RequestSection::Scripts,
        _ => state.request_tab == RequestSection::Body,
    };
    (shown && field(state, *slot).key == *key).then_some(*slot)
}

/// Puts the text of an editor into the request after it changed.
fn edited(app: &mut App, slot: CodeSlot) -> Task<Msg> {
    let text = field(&app.http, slot).text();
    match slot {
        CodeSlot::Body => super::http_update_body::update_body_text(app, "text", text),
        CodeSlot::Query => super::http_update_body::update_body_text(app, "query", text),
        CodeSlot::Variables => super::http_update_body::update_body_text(app, "variables", text),
        CodeSlot::Script => {
            app.http.request_is_dirty = true;
            crate::app::http_editor::commit_section(&mut app.http);
            super::persist_tabs(app)
        }
    }
}

/// Runs `change` on an editor's text and, if it changed, keeps the request in step.
fn changing(app: &mut App, slot: CodeSlot, change: impl FnOnce(&mut CodeField)) -> Task<Msg> {
    let held = field_mut(&mut app.http, slot);
    let before = held.editor.buffer().revision();
    change(held);
    if held.editor.buffer().revision() == before {
        return Task::none();
    }
    let task = edited(app, slot);
    crate::app::http_view_data::refresh(&mut app.http);
    task
}

/// The keys of the focused editor and its find bar, ahead of the page's own shortcuts.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        text,
        ..
    } = event
    else {
        return None;
    };
    let state = &app.http;
    if state.page != HttpPage::Collections
        || state.menu.is_some()
        || state.trust_ask.is_some()
        || state.save_as.is_some()
    {
        return None;
    }
    let modifiers = *modifiers;
    let chord = modifiers.control() && !modifiers.alt();
    if matches!(key, Key::Named(Named::Escape)) {
        if let Some(slot) = app.http.code.find.take() {
            focus(&mut app.http, slot);
            return Some(Task::none());
        }
        if app.http.code.card_at.take().is_some() && app.http.variable_card.take().is_some() {
            app.http.variable_text = None;
            return Some(Task::none());
        }
        return None;
    }
    let latin = match key.as_ref() {
        Key::Character(_) => key
            .to_latin(*physical_key)
            .map(|latin| latin.to_ascii_lowercase()),
        _ => None,
    };
    let slot = focused(&app.http);
    if chord && latin == Some('f') {
        let slot = slot.or(app.http.code.find)?;
        return Some(open_find(app, slot));
    }
    let slot = slot?;
    // Send and the next request tab stay the page's.
    if modifiers.control() && matches!(key, Key::Named(Named::Enter | Named::Tab)) {
        return None;
    }
    let typed = typed_text(text.as_deref(), modifiers);
    if matches!(key, Key::Named(Named::Enter)) && !modifiers.alt() {
        return Some(changing(app, slot, new_line));
    }
    let indent = IndentRules {
        unit: "  ".to_owned(),
        tab_size: 2,
    };
    let mut done = KeyDone::Pass;
    let task = changing(app, slot, |held| {
        let page = held.view.page_rows().unwrap_or(1);
        let surface = Surface {
            editor: &mut held.editor,
            view: &held.view,
            language: held.language,
            indent: &indent,
        };
        done = edit_key(surface, key, latin, typed, modifiers, page);
    });
    match done {
        KeyDone::Done => Some(task),
        KeyDone::Copy(cut) => Some(copy(app, slot, cut)),
        KeyDone::Paste => {
            let name = field(&app.http, slot).key.clone();
            Some(iced::clipboard::read().map(move |text| {
                Msg::Http(HttpMsg::Code(CodeMsg::Pasted(
                    slot,
                    name.clone(),
                    text.unwrap_or_default(),
                )))
            }))
        }
        KeyDone::Save | KeyDone::Pass => None,
    }
}

/// A new line under the indent of the one the caret is on, one step deeper after an opening bracket.
fn new_line(held: &mut CodeField) {
    let buffer = held.editor.buffer();
    let at = buffer.position_of(held.editor.selections().primary().start());
    let line = buffer.line(at.line).unwrap_or_default();
    let before: String = line.chars().take(at.column).collect();
    let mut indent: String = before
        .chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .collect();
    if before.trim_end().ends_with(['{', '[', '(']) {
        indent.push_str("  ");
    }
    let _ = held.editor.insert_text(&format!("\n{indent}"));
}

fn copy(app: &mut App, slot: CodeSlot, cut: bool) -> Task<Msg> {
    let held = field(&app.http, slot);
    let content = held
        .editor
        .selections()
        .items()
        .iter()
        .map(|selection| {
            held.editor
                .buffer()
                .slice(selection.start(), selection.end())
        })
        .collect::<Vec<_>>()
        .join("\n");
    if content.is_empty() {
        return Task::none();
    }
    let task = if cut {
        changing(app, slot, |held| {
            let _ = held.editor.delete_backward();
        })
    } else {
        Task::none()
    };
    Task::batch([task, crate::app::clips::copied(app, content)])
}

fn focus(state: &mut HttpState, slot: CodeSlot) {
    state.code.focus = Some((slot, field(state, slot).key.clone()));
}

fn open_find(app: &mut App, slot: CodeSlot) -> Task<Msg> {
    let held = field(&app.http, slot);
    let chosen = held.editor.selections().primary();
    let chosen = held.editor.buffer().slice(chosen.start(), chosen.end());
    if !chosen.is_empty() && !chosen.contains('\n') {
        app.http.code.query = chosen;
    }
    app.http.code.find = Some(slot);
    app.http.code.focus = None;
    Task::batch([
        iced::widget::operation::focus(find_id()),
        iced::widget::operation::select_all(find_id()),
    ])
}

/// Selects the match after the caret, or before it.
fn step(state: &mut HttpState, forward: bool, from_start: bool) {
    let Some(slot) = state.code.find else {
        return;
    };
    let query = state.code.query.clone();
    let held = field_mut(state, slot);
    let matches = held
        .view
        .matches(held.editor.buffer(), &query, FindOptions::default());
    let Ok(matches) = matches.as_ref() else {
        return;
    };
    let chosen = held.editor.selections().primary();
    let found = if forward {
        let from = if from_start {
            chosen.start()
        } else {
            chosen.end()
        };
        matches
            .iter()
            .find(|found| found.start >= from)
            .or(matches.first())
    } else {
        matches
            .iter()
            .rev()
            .find(|found| found.end <= chosen.start())
            .or(matches.last())
    };
    if let Some(found) = found {
        held.editor.set_selections(Selections::single(Selection {
            anchor: found.start,
            head: found.end,
        }));
        held.view.reveal();
    }
}

pub(super) fn update(app: &mut App, message: CodeMsg) -> Task<Msg> {
    match message {
        CodeMsg::Pointer(slot, event) => return pointer(app, slot, event),
        CodeMsg::Pasted(slot, name, text) => {
            if focused(&app.http) == Some(slot) && field(&app.http, slot).key == name {
                return changing(app, slot, |held| {
                    let _ = held
                        .editor
                        .insert_text(&dawsha_editor::buffer::normalise_inserted(&text));
                });
            }
        }
        CodeMsg::Find(query) => {
            app.http.code.query = query;
            step(&mut app.http, true, true);
        }
        CodeMsg::FindStep(forward) => step(&mut app.http, forward, false),
        CodeMsg::FindClose => {
            if let Some(slot) = app.http.code.find.take() {
                focus(&mut app.http, slot);
            }
        }
        CodeMsg::Hover(over) => return hover(&mut app.http, over),
        CodeMsg::OnCard(true) => app.http.code.seq += 1,
        CodeMsg::OnCard(false) => return hover(&mut app.http, None),
        CodeMsg::HoverDue(seq) if seq == app.http.code.seq => {
            let state = &mut app.http;
            match state.code.pending.take() {
                Some((name, at)) => {
                    state.variable_card = Some(name);
                    state.code.card_at = Some(at);
                }
                None if state.code.card_at.take().is_some() => state.variable_card = None,
                None => {}
            }
        }
        CodeMsg::HoverDue(_) => {}
    }
    Task::none()
}
