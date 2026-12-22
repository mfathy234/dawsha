//! The popover menus from the New session menu: the folder menu and the Resume menu.

use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Lead, Look};
use iced::widget::{Column, Row};
use iced::{Element, Length};

use super::home_marks::agent_mark;

/// Where these menus hang: under the New session button at the end of the top bar.
const ANCHOR: Anchor = Anchor::TopEnd(ui::tokens::SP4);

/// The Resume menu: saved Claude Code, Codex and Antigravity sessions for the current folder.
pub(super) fn resume_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    body = body.push(ui::menu_group(&look, "Resume a session")).push(
        ui::field(&look, "Search sessions", app.resume_query.clone())
            .search()
            .on_input(Msg::ResumeQuery),
    );
    let mut folders = app.settings.recent_folders.clone();
    if let Some(current) = app.settings.folder.as_ref() {
        if !folders
            .iter()
            .any(|folder| crate::recent::same(folder, current))
        {
            folders.insert(0, current.clone());
        }
    }
    let selected = app
        .resume_project
        .as_deref()
        .map(crate::recent::label)
        .unwrap_or_else(|| "All projects".into());
    body = body.push(
        ui::btn(&look, ui::Kind::Default, format!("Project: {selected}  ▾"))
            .on_press(Msg::ToggleResumeProjects),
    );
    if app.resume_project_menu {
        let mut options = vec![ui::menu_item(
            &look,
            Lead::None,
            "All projects",
            None,
            app.resume_project.is_none(),
            Some(Msg::ResumeProject(None)),
        )];
        for folder in &folders {
            options.push(ui::menu_item(
                &look,
                Lead::Icon(icons::FOLDER),
                crate::recent::label(folder),
                Some(folder.clone()),
                app.resume_project
                    .as_deref()
                    .is_some_and(|selected| crate::recent::same(selected, folder)),
                Some(Msg::ResumeProject(Some(folder.clone()))),
            ));
        }
        body = body.push(ui::menu(&look, 420.0, options));
    }
    let mut agents = Row::new().spacing(ui::tokens::SP1);
    for (agent, label) in [
        (None, "All agents"),
        (Some(dawsha_agents::scan::Agent::Claude), "Claude Code"),
        (Some(dawsha_agents::scan::Agent::Codex), "Codex"),
        (Some(dawsha_agents::scan::Agent::Agy), "Antigravity"),
    ] {
        agents = agents.push(
            ui::chip(
                &look,
                if app.resume_agent == agent {
                    ui::Tone::Accent
                } else {
                    ui::Tone::Neutral
                },
                label,
            )
            .on_press(Msg::ResumeAgent(agent)),
        );
    }
    body = body.push(agents.wrap());
    for folder in &app.resume_missing {
        body = body.push(ui::empty_line(
            &look,
            format!("Project folder is missing: {folder}"),
        ));
    }
    match &app.resumable {
        None => body = body.push(ui::loading(&look, "Looking for sessions…")),
        Some(found) => {
            let query = app.resume_query.to_lowercase();
            let visible = found.iter().filter(|entry| {
                app.resume_project
                    .as_deref()
                    .is_none_or(|folder| crate::recent::same(folder, &entry.folder))
                    && app
                        .resume_agent
                        .is_none_or(|agent| agent == entry.session.agent)
                    && (query.is_empty()
                        || entry.session.title.to_lowercase().contains(&query)
                        || entry.folder.to_lowercase().contains(&query))
            });
            let mut count = 0;
            for entry in visible {
                count += 1;
                let kind = match entry.session.agent {
                    dawsha_agents::scan::Agent::Claude => Kind::Claude,
                    dawsha_agents::scan::Agent::Codex => Kind::Codex,
                    dawsha_agents::scan::Agent::Agy => Kind::Antigravity,
                };
                let label = format!(
                    "{} · {}",
                    crate::recent::label(&entry.folder),
                    ago(entry.session.modified)
                );
                body = body.push(ui::menu_item(
                    &look,
                    Lead::Element(agent_mark(&look, kind, app.settings.theme)),
                    entry.session.title.clone(),
                    Some(label),
                    false,
                    Some(Msg::Resume(entry.clone())),
                ));
            }
            if count == 0 {
                body = body.push(ui::empty_line(&look, "No sessions match these filters."));
            }
        }
    }
    let content = ui::menu(&look, 520.0, vec![body.width(Length::Fill).into()]);
    ui::popup_layer(content, ANCHOR, Msg::ToggleResume)
}

/// Project shell commands, newest first; choosing one types it into the focused shell.
pub(super) fn shell_history_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut items = vec![ui::menu_group(&look, "Project shell history")];
    items.push(
        ui::field(
            &look,
            "Search project commands",
            app.shell_history_query.clone(),
        )
        .search()
        .on_input(Msg::ShellHistorySearch)
        .into(),
    );
    match &app.shell_history.entries {
        None => items.push(ui::loading(&look, "Reading project commands…")),
        Some(entries) => {
            let query = app.shell_history_query.to_lowercase();
            let mut shown = 0;
            for entry in entries
                .iter()
                .filter(|entry| entry.command.to_lowercase().contains(&query))
            {
                shown += 1;
                items.push(ui::menu_item(
                    &look,
                    Lead::Icon(icons::TERMINAL),
                    entry.command.clone(),
                    Some(entry.cwd.clone()),
                    false,
                    Some(Msg::TypeShellHistory(entry.command.clone())),
                ));
            }
            if shown == 0 {
                items.push(ui::empty_line(&look, "No commands yet."));
            }
        }
    }
    items.push(
        ui::tc(
            &look,
            ui::Role::Caption,
            ui::Ink::Text3,
            "Enter types the command. It does not run it.",
        )
        .into(),
    );
    ui::popup_layer(
        ui::menu(&look, 520.0, items),
        ANCHOR,
        Msg::ToggleShellHistory,
    )
}

/// "5 min ago", "3 h ago", "2 days ago".
fn ago(when: std::time::SystemTime) -> String {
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
