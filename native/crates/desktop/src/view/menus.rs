//! The popover menus from the New session menu: the folder menu and the Resume menu.

use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Lead, Look};
use iced::Element;

use super::home_marks::agent_mark;

/// Where these menus hang: under the New session button at the end of the top bar.
const ANCHOR: Anchor = Anchor::TopEnd(ui::tokens::SP4);

/// The Resume menu: saved Claude Code, Codex and Antigravity sessions for the current folder.
pub(super) fn resume_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    let mut items = vec![ui::menu_group(&look, format!("Resume in {folder}"))];
    match &app.resumable {
        None => items.push(ui::menu_item(
            &look,
            Lead::None,
            "Looking for sessions…",
            None,
            false,
            None,
        )),
        Some(found) if found.is_empty() => {
            let hint = if app.settings.folder.is_some() {
                "No Claude Code, Codex or Antigravity sessions were saved in this folder yet."
            } else {
                "Choose a folder first: sessions are listed per folder."
            };
            items.push(ui::list_row(&look, hint).light().into());
        }
        Some(found) => {
            for session in found {
                let kind = match session.agent {
                    dawsha_agents::scan::Agent::Claude => Kind::Claude,
                    dawsha_agents::scan::Agent::Codex => Kind::Codex,
                    dawsha_agents::scan::Agent::Agy => Kind::Antigravity,
                };
                items.push(ui::menu_item(
                    &look,
                    Lead::Element(agent_mark(&look, kind, app.settings.theme)),
                    session.title.clone(),
                    Some(match app.settings.tidy_notes.get(&session.id) {
                        Some(note) => format!("{note} · {}", ago(session.modified)),
                        None => ago(session.modified),
                    }),
                    false,
                    Some(Msg::Resume(session.clone())),
                ));
            }
        }
    }
    ui::popup_layer(ui::menu(&look, 460.0, items), ANCHOR, Msg::ToggleResume)
}

/// "5 min ago", "3 h ago", "2 days ago".
pub(super) fn ago(when: std::time::SystemTime) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(when)
        .map_or(0, |d| d.as_secs());
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        86_400..=172_799 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// The folder menu: recent folders and the system picker.
pub(super) fn folder_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let current = app.settings.folder.as_deref();
    let mut items = vec![ui::menu_group(&look, "New sessions start in")];
    for folder in &app.settings.recent_folders {
        let on = current.is_some_and(|c| crate::recent::same(c, folder));
        items.push(
            ui::list_row(&look, crate::recent::label(folder))
                .lead(Lead::Icon(icons::FOLDER))
                .secondary(folder.clone())
                .selected(on)
                .on_press(Msg::UseFolder(folder.clone()))
                .into(),
        );
    }
    if app.settings.recent_folders.is_empty() {
        items.push(ui::menu_item(
            &look,
            Lead::None,
            "No folders yet.",
            None,
            false,
            None,
        ));
    }
    items.push(ui::menu_separator(&look));
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::FOLDER_LARGE),
        "Choose a folder…",
        None,
        false,
        Some(Msg::PickFolder),
    ));
    ui::popup_layer(ui::menu(&look, 320.0, items), ANCHOR, Msg::ToggleFolders)
}
