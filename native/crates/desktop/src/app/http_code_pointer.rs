//! What the pointer does on a code editor, and the card of the variable it rests on.

use super::{field, field_mut, focus, focused, CardAt, CodeField, CodeMsg, CodeSlot};
use crate::app::files::editor::{pointer_select, PointerClick};
use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::{App, Msg};
use crate::ui::code_editor::Event;
use dawsha_editor::{Selection, Selections};
use iced::Task;
use std::time::Duration;

const SHOW_DELAY: Duration = Duration::from_millis(300);
const HIDE_DELAY: Duration = Duration::from_millis(250);

/// Opens or closes the hover card a moment later, as the released card does.
pub(super) fn hover(state: &mut HttpState, over: Option<(String, CardAt)>) -> Task<Msg> {
    // A card being typed into stays.
    if state.variable_text.is_some() {
        return Task::none();
    }
    let open = state.code.card_at.is_some() && state.variable_card.is_some();
    let delay = match over {
        Some((name, at)) => {
            if state.variable_card.as_ref() == Some(&name)
                && state.code.card_at.as_ref() == Some(&at)
            {
                state.code.pending = None;
                state.code.seq += 1;
                return Task::none();
            }
            if state.code.pending.as_ref() == Some(&(name.clone(), at.clone())) {
                return Task::none();
            }
            state.code.pending = Some((name, at));
            SHOW_DELAY
        }
        None => {
            if state.code.pending.take().is_none() && !open {
                return Task::none();
            }
            HIDE_DELAY
        }
    };
    state.code.seq += 1;
    let seq = state.code.seq;
    crate::work::perform(
        async move {
            tokio::time::sleep(delay).await;
            seq
        },
        |seq| Msg::Http(HttpMsg::Code(CodeMsg::HoverDue(seq))),
    )
}

pub(super) fn pointer(app: &mut App, slot: CodeSlot, event: Event) -> Task<Msg> {
    let modifiers = app.modifiers;
    match event {
        Event::Press { offset, clicks } => {
            focus(&mut app.http, slot);
            if app.http.code.card_at.take().is_some() {
                app.http.variable_card = None;
                app.http.variable_text = None;
            }
            app.http.code.pending = None;
            if app.http.menu == Some(HttpMenu::Snippets) {
                app.http.menu = None;
            }
            let click = match clicks {
                1 => PointerClick::Single,
                2 => PointerClick::Double,
                _ => PointerClick::Triple,
            };
            let held = field_mut(&mut app.http, slot);
            let anchor = held.editor.selections().primary().anchor;
            pointer_select(
                &mut held.editor,
                offset,
                click,
                modifiers.alt(),
                modifiers.shift(),
            );
            app.http.code.drag = if modifiers.alt() {
                None
            } else if modifiers.shift() {
                Some(anchor)
            } else {
                Some(field(&app.http, slot).editor.selections().primary().anchor)
            };
        }
        Event::Drag { offset } => {
            if let Some(anchor) = app.http.code.drag {
                field_mut(&mut app.http, slot)
                    .editor
                    .set_selections(Selections::single(Selection {
                        anchor,
                        head: offset,
                    }));
            }
        }
        Event::Release => app.http.code.drag = None,
        Event::Blur => {
            if focused(&app.http) == Some(slot) {
                app.http.code.focus = None;
            }
        }
        Event::Hover { offset } => {
            let held = field(&app.http, slot);
            let over = variable_at(held, offset).and_then(|(name, start)| {
                let caret = held.view.caret_at(held.editor.buffer(), start)?;
                let at = iced::Point::new(caret.x, caret.top);
                Some((
                    name,
                    CardAt::Editor {
                        slot,
                        at,
                        row: caret.line,
                    },
                ))
            });
            return hover(&mut app.http, over);
        }
        Event::Folded { line } => {
            let held = field_mut(&mut app.http, slot);
            let buffer = held.editor.buffer();
            let caret = buffer.position_of(held.editor.selections().primary().head);
            let inside = caret.line > line
                && dawsha_editor::structure::fold_end(buffer, line, 2)
                    .is_some_and(|end| end >= caret.line);
            if let Some(end) = buffer.line_end(line).filter(|_| inside) {
                held.editor.set_selections(Selections::at(end));
            }
        }
        Event::Composed => {
            let Some(text) = field(&app.http, slot).view.take_composed() else {
                return Task::none();
            };
            return super::changing(app, slot, |held| {
                let _ = held.editor.insert_composed(&text);
            });
        }
        Event::Gutter { .. } | Event::Context { .. } => {}
    }
    Task::none()
}

/// The `{{name}}` under `offset` and where it starts.
fn variable_at(held: &CodeField, offset: usize) -> Option<(String, usize)> {
    let buffer = held.editor.buffer();
    let at = buffer.position_of(offset);
    let line = buffer.line(at.line)?;
    if !line.contains("{{") {
        return None;
    }
    let mut column = 0;
    for (text, variable) in crate::ui::http_field::variable_parts(&line, &[]) {
        let end = column + text.chars().count();
        if variable.is_some() && at.column >= column && at.column < end {
            let name = text.trim_start_matches("{{").trim_end_matches("}}").trim();
            return Some((name.to_owned(), buffer.line_start(at.line)? + column));
        }
        column = end;
    }
    None
}
