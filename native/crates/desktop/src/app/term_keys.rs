//! The keys of whatever is open over a terminal.

use super::term_tools::{block_text, close, reading_id};
use super::App;
use super::Msg;
use crate::term_blocks::{self, BlockKind};
use crate::term_state::Open;
use iced::keyboard::{self, key::Named, Key};
use iced::widget::operation;
use iced::Task;

/// Keys while something is open over the focused terminal; None lets the window's own keys run.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let (session, open) = app.term.open.as_ref()?;
    let shown = app.panes.get(app.focused).map(|p| p.snapshot.session) == Some(*session)
        && super::keys::terminal_shown(app);
    if !shown {
        app.term.open = None;
        return None;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let command = modifiers.control() || modifiers.alt() || modifiers.logo();
    // The window's own shortcuts still run; no other key reaches the program from behind a panel.
    let shortcut = match event {
        keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } => crate::shortcuts::key_press(key, *physical_key, *modifiers).is_some_and(|press| {
            crate::commands::is_palette_press(app, &press)
                || crate::commands::for_press(app, &press).is_some()
        }),
        _ => false,
    };
    if matches!(key, Key::Named(Named::Escape)) {
        return Some(close(app));
    }
    match open {
        Open::Reading { .. } => {
            if command {
                return (!shortcut).then(Task::none);
            }
            let step = |share: f32| {
                let pane = app.panes.get(app.focused);
                let height = pane.map_or_else(|| app.cell().1, |p| app.pane_cell(p).1)
                    * f32::from(pane.map_or(24, |p| p.snapshot.rows));
                operation::scroll_by(
                    reading_id(),
                    operation::AbsoluteOffset {
                        x: 0.0,
                        y: share * height,
                    },
                )
            };
            match key {
                Key::Named(Named::PageUp) => Some(step(-0.9)),
                Key::Named(Named::PageDown) => Some(step(0.9)),
                Key::Named(Named::ArrowUp) => Some(step(-0.1)),
                Key::Named(Named::ArrowDown) => Some(step(0.1)),
                _ => {
                    // Typing goes back to the live terminal and reaches the program.
                    let bytes = crate::input::bytes_for(event)?;
                    let typed = matches!(key, Key::Character(_) | Key::Named(Named::Space))
                        || matches!(key, Key::Named(Named::Enter | Named::Backspace));
                    let closed = close(app);
                    Some(match typed {
                        true => Task::batch([closed, super::keys::send_input(app, bytes)]),
                        false => closed,
                    })
                }
            }
        }
        Open::Outline { query, index } => {
            let blocks = app.term.blocks(*session);
            let entries = term_blocks::outline(blocks, query);
            let count = entries.len().max(1);
            let step = match key {
                Key::Named(Named::ArrowDown) => 1,
                Key::Named(Named::ArrowUp) => count - 1,
                Key::Character(c) if modifiers.control() && c.eq_ignore_ascii_case("c") => {
                    let entry = entries.get(*index)?;
                    let text = match blocks.get(entry.block) {
                        Some(block) if block.kind == BlockKind::Prompt => Some(entry.title.clone()),
                        _ => block_text(app, *session, entry.block, true),
                    };
                    return Some(text.map_or_else(Task::none, |t| super::clips::copied(app, t)));
                }
                // The field takes the rest; nothing reaches the program.
                _ => return (!shortcut).then(Task::none),
            };
            if let Some((_, Open::Outline { index, .. })) = app.term.open.as_mut() {
                *index = (*index + step) % count;
            }
            Some(Task::none())
        }
        Open::Menu { .. } | Open::Path { .. } => {
            app.term.open = None;
            None
        }
        Open::Pick { .. } | Open::Summary { .. } => (!shortcut).then(Task::none),
    }
}
