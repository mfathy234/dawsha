//! N, P and V step through and tick the review's files, and no key edits a file hidden under its diff.

use iced::keyboard::{Key, Modifiers};
use iced::Task;

use super::editor::read_only_edit_key;
use crate::app::{App, Msg};
use crate::files_ui::{FilesMode, FilesMsg, ScmUi};

/// Whether the Changes view covers the editor area.
fn diff_shown(app: &App) -> bool {
    let files = &app.files;
    if files.mode != FilesMode::SourceControl {
        return false;
    }
    if files.scm.since_selected.is_some() {
        return files.scm.since_diff.is_some();
    }
    let Some(path) = files.scm.selected.as_deref() else {
        return false;
    };
    files.active_path().is_none_or(|active| active == path)
        && (files.scm.diff.is_some()
            || files
                .scm
                .panel
                .image
                .as_ref()
                .is_some_and(|image| image.path == path))
}

pub(super) fn key(app: &mut App, key: &Key, modifiers: Modifiers) -> Option<Task<Msg>> {
    let scm = &app.files.scm;
    if app.files.mode != FilesMode::SourceControl
        || scm.panel.commit.is_some()
        || scm.panel.menu.is_some()
        || scm.panel.new_branch
        || scm.commit_detail.is_some()
        || scm.discard.is_some()
    {
        return None;
    }
    let shown = diff_shown(app);
    let plain = !(modifiers.control() || modifiers.alt() || modifiers.shift() || modifiers.logo());
    if plain && (shown || !app.files.editor_focus) {
        if let Key::Character(letter) = key {
            let message = match letter.to_lowercase().as_str() {
                "n" => Some(ScmUi::Step(true)),
                "p" => Some(ScmUi::Step(false)),
                "v" => scm.selected.clone().map(|path| {
                    let on = !scm.panel.viewed.contains(&path);
                    ScmUi::Viewed(path, on)
                }),
                _ => None,
            };
            if let Some(message) = message {
                return Some(Task::done(Msg::Files(FilesMsg::Scm(message))));
            }
        }
    }
    let saves =
        modifiers.control() && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("s"));
    (shown && !saves && read_only_edit_key(key, modifiers)).then(Task::none)
}
