//! The popover menus from the New session menu: the folder menu and the Resume menu.

use crate::app::{App, Msg, ResumeEntry};
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Lead, Look};
use iced::widget::{Column, Row};
use iced::{Element, Length};

use super::home_marks::agent_mark;

/// Where these menus hang: under the New session button at the end of the top bar.
const ANCHOR: Anchor = Anchor::TopEnd(ui::tokens::SP4);
const LIST_HEIGHT: f32 = 420.0;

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
    let all = app.resume_project.is_none();
    let chosen = app
        .resume_project
        .clone()
        .or_else(|| folders.first().cloned());
    let every = folders.first().cloned();
    let mut projects = Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(iced::alignment::Vertical::Center);
    if let Some(name) = chosen.as_deref().map(crate::recent::label) {
        projects = projects.push(
            ui::btn(&look, ui::Kind::Default, name)
                .size(ui::Size::Sm)
                .trailing(icons::CHEVRON_DOWN)
                .on_press(Msg::ToggleResumeProjects),
        );
    }
    projects = projects.push(ui::check(&look, "Search all projects", all, move |on| {
        Msg::ResumeProject(if on { None } else { every.clone() })
    }));
    body = body.push(projects);
    if app.resume_project_menu {
        for folder in &folders {
            let selected = app
                .resume_project
                .as_deref()
                .is_some_and(|current| crate::recent::same(current, folder));
            body = body.push(ui::menu_item(
                &look,
                Lead::Icon(icons::FOLDER),
                crate::recent::label(folder),
                None,
                selected,
                Some(Msg::ResumeProject(Some(folder.clone()))),
            ));
        }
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
    let missing =
        crate::app::missing_project_notice(&app.resume_missing, app.resume_project.as_deref());
    if let Some(missing) = missing {
        body = body.push(ui::empty_line(&look, missing));
    }
    match &app.resumable {
        None => body = body.push(ui::loading(&look, "Looking for sessions…")),
        Some(found) => {
            let query = app.resume_query.to_lowercase();
            let visible: Vec<_> = found
                .iter()
                .filter(|entry| {
                    app.resume_project
                        .as_deref()
                        .is_none_or(|folder| crate::recent::same(folder, &entry.folder))
                        && app
                            .resume_agent
                            .is_none_or(|agent| agent == entry.session.agent)
                        && (query.is_empty()
                            || shown_title(app, entry).to_lowercase().contains(&query)
                            || entry.folder.to_lowercase().contains(&query))
                })
                .collect();
            if visible.is_empty() {
                body = body.push(ui::empty_line(&look, "No sessions match these filters."));
            } else {
                body = body.push(ui::scroll_fit(
                    &look,
                    session_rows(app, &look, &visible),
                    LIST_HEIGHT,
                ));
                body = body.push(ui::menu_group(&look, footer(&visible)));
            }
        }
    }
    let content = ui::menu(&look, 520.0, vec![body.width(Length::Fill).into()]);
    ui::popup_layer(content, ANCHOR, Msg::ToggleResume)
}

/// The name the owner gave the saved session, else the one the agent recorded.
fn shown_title(app: &App, entry: &ResumeEntry) -> String {
    let agent = match entry.session.agent {
        dawsha_agents::scan::Agent::Claude => Kind::Claude,
        dawsha_agents::scan::Agent::Codex => Kind::Codex,
        dawsha_agents::scan::Agent::Agy => Kind::Antigravity,
    };
    let kept = agent
        .agent()
        .and_then(|agent| app.settings.care.kept(agent, &entry.session.id));
    kept.and_then(|(name, _)| name)
        .unwrap_or_else(|| entry.session.title.clone())
}

fn session_rows<'a>(app: &'a App, look: &Look, visible: &[&'a ResumeEntry]) -> Column<'a, Msg> {
    let now = std::time::SystemTime::now();
    let mut rows = Column::new().spacing(ui::tokens::SP_H);
    let mut group = "";
    for entry in visible {
        let age = age_group(now, entry.session.modified);
        if age != group {
            group = age;
            rows = rows.push(ui::menu_group(look, group));
        }
        let kind = match entry.session.agent {
            dawsha_agents::scan::Agent::Claude => Kind::Claude,
            dawsha_agents::scan::Agent::Codex => Kind::Codex,
            dawsha_agents::scan::Agent::Agy => Kind::Antigravity,
        };
        // The age comes first so an Arabic folder name does not turn the line right to left.
        let meta = format!(
            "{} · {}",
            ago(entry.session.modified),
            crate::recent::label(&entry.folder)
        );
        let meta = match app.settings.tidy_notes.get(&entry.session.id) {
            Some(note) => format!("{note} · {meta}"),
            None => meta,
        };
        rows = rows.push(
            ui::list_row(look, shown_title(app, entry))
                .lead(Lead::Element(agent_mark(look, kind, app.settings.theme)))
                .secondary(meta)
                .on_press(Msg::Resume((*entry).clone())),
        );
    }
    rows
}

fn age_group(now: std::time::SystemTime, when: std::time::SystemTime) -> &'static str {
    match now.duration_since(when).map_or(0, |age| age.as_secs()) {
        0..=86_399 => "Today",
        86_400..=172_799 => "Yesterday",
        _ => "Earlier",
    }
}

fn footer(visible: &[&ResumeEntry]) -> String {
    let projects: std::collections::HashSet<&str> =
        visible.iter().map(|entry| entry.folder.as_str()).collect();
    let sessions = if visible.len() == 1 {
        "session"
    } else {
        "sessions"
    };
    let noun = if projects.len() == 1 {
        "project"
    } else {
        "projects"
    };
    format!(
        "{} {sessions} across {} {noun}",
        visible.len(),
        projects.len()
    )
}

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
        ANCHOR,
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
