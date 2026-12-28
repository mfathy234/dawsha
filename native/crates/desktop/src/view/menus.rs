//! The popover menus from the New session menu: the folder menu and the shell history.

use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Lead, Look};
use iced::widget::Column;
use iced::Element;

/// Under the top bar's end, before the window's own buttons.
pub(super) fn bar_end(app: &App) -> Anchor {
    Anchor::TopEnd(ui::tokens::SP4 + app.caption_room())
}

/// Where the New session menus hang: under their button at the end of the top bar or in the sidebar, and beside the
/// folded sidebar. Settings hides the sidebar, so they hang from the bar's end there.
pub(super) fn new_anchor(app: &App) -> Anchor {
    if !app.settings.appearance.framed() || app.show_settings {
        bar_end(app)
    } else if app.sidebar_folded() {
        beside_rail()
    } else {
        Anchor::At(ui::tokens::SP2, 84.0)
    }
}

fn beside_rail() -> Anchor {
    Anchor::At(
        crate::theme::RAIL + ui::tokens::SP1,
        ui::tokens::TOP_BAR - ui::tokens::SP1,
    )
}

/// Where the list of a button near the sidebar's top end edge hangs, `inset` from that edge; under the top bar's end
/// without the Sidebar frame.
pub(super) fn tool_anchor(app: &App, inset: f32) -> Anchor {
    if !app.settings.appearance.framed() || app.show_settings {
        bar_end(app)
    } else if app.sidebar_folded() {
        beside_rail()
    } else {
        Anchor::At(
            app.sidebar_width() - inset,
            ui::tokens::TOP_BAR - ui::tokens::SP1,
        )
    }
}

const LIST_HEIGHT: f32 = 420.0;

/// Project shell commands, newest first; choosing one types it into the focused shell.
pub(super) fn shell_history_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut items = vec![ui::menu_group(&look, "Project shell history")];
    let needle = app.shell_history_query.to_lowercase();
    let first = app
        .shell_history
        .entries
        .iter()
        .flatten()
        .find(|entry| entry.command.to_lowercase().contains(&needle));
    let mut search = ui::field(
        &look,
        "Search project commands",
        app.shell_history_query.clone(),
    )
    .search()
    .on_input(Msg::ShellHistorySearch);
    if let Some(entry) = first {
        search = search.on_submit(Msg::TypeShellHistory(entry.command.clone()));
    }
    items.push(search.into());
    match &app.shell_history.entries {
        None => items.push(ui::loading(&look, "Reading project commands…")),
        Some(entries) => {
            let query = app.shell_history_query.to_lowercase();
            let shown: Vec<_> = entries
                .iter()
                .filter(|entry| entry.command.to_lowercase().contains(&query))
                .collect();
            if shown.is_empty() {
                items.push(ui::empty_line(&look, "No commands yet."));
            } else {
                let rows = shown.iter().map(|entry| {
                    ui::list_row(&look, entry.command.clone())
                        .lead(Lead::Icon(icons::TERMINAL))
                        .secondary(entry.cwd.clone())
                        .on_press(Msg::TypeShellHistory(entry.command.clone()))
                        .into()
                });
                items.push(ui::scroll_fit(
                    &look,
                    Column::with_children(rows),
                    LIST_HEIGHT,
                ));
            }
        }
    }
    items.push(ui::menu_group(
        &look,
        "Enter types the command. It does not run it.",
    ));
    ui::popup_layer(
        ui::menu(&look, 520.0, items),
        new_anchor(app),
        Msg::ToggleShellHistory,
    )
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
    let folders = app.settings.project_folders();
    for folder in &folders {
        let on = current.is_some_and(|c| crate::recent::same(c, folder));
        items.push(
            ui::list_row(&look, crate::cli::project_name(app, folder))
                .lead(super::sidebar::folder_lead(app, folder))
                .secondary(folder.clone())
                .selected(on)
                .on_press(Msg::UseFolder(folder.clone()))
                .into(),
        );
    }
    if folders.is_empty() {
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
    ui::popup_layer(
        ui::dropdown_panel(&look, 320.0, items),
        new_anchor(app),
        Msg::ToggleFolders,
    )
}
