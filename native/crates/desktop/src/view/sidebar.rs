//! The session list on the left: the open folder as a project, its sessions with their state,
//! and a foot bar. Built only from the design system (`crate::ui`).

use crate::app::{App, Msg};
use crate::pane::{Kind as Agent, Pane};
use crate::theme::{mark, Palette};
use crate::ui::{self, icons, IconSize, Lead, Look, Tone};
use dawsha_status::rules::RuleState;
use iced::widget::{column, row};
use iced::Element;

pub(super) fn sidebar(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let top = row![
        ui::btn(&look, ui::Kind::Default, "New session")
            .icon(icons::PLUS)
            .fill()
            .on_press(Msg::ToggleNew),
        ui::icon_btn(
            &look,
            icons::PANEL_LEFT,
            "Side panel",
            IconSize::Md,
            app.panel.open,
            Some(Msg::TogglePanel)
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let project = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    let mut list = column![ui::group_header(&look, "Projects", vec![])].spacing(2);
    list = list.push(
        ui::list_row(&look, project)
            .lead(Lead::Icon(icons::FOLDER))
            .trailing(ui::counter(
                &look,
                Tone::Neutral,
                app.panes.len().to_string(),
            ))
            .on_press(Msg::ToggleFolders),
    );
    let folders = &app.settings.recent_folders;
    for root in folders {
        let group = app.home.project_groups.get(root);
        if group.is_some_and(|group| group.root_id != *root) {
            continue;
        }
        let root_name = crate::recent::label(root);
        let root_lead = app
            .home
            .icon_paths
            .get(root)
            .and_then(Option::as_deref)
            .map(|path| Lead::Element(ui::project_icon(path, ui::tokens::ICON_XL)))
            .unwrap_or(Lead::Icon(icons::FOLDER));
        list = list.push(
            ui::list_row(&look, root_name)
                .light()
                .lead(root_lead)
                .trailing(ui::icon_btn(
                    &look,
                    icons::SETTINGS,
                    "Choose project icon",
                    IconSize::Sm,
                    false,
                    Some(Msg::OpenProjectSettings(root.clone())),
                ))
                .on_press(Msg::UseFolder(root.clone())),
        );
        for worktree in folders {
            if app
                .home
                .project_groups
                .get(worktree)
                .is_some_and(|group| group.root_id == *root && worktree != root)
            {
                let name = app
                    .home
                    .project_groups
                    .get(worktree)
                    .and_then(|group| group.worktree.clone())
                    .unwrap_or_else(|| crate::recent::label(worktree));
                let worktree_lead = app
                    .home
                    .icon_paths
                    .get(worktree)
                    .and_then(Option::as_deref)
                    .map(|path| Lead::Element(ui::project_icon(path, ui::tokens::ICON_XL)))
                    .unwrap_or(Lead::Icon(icons::FOLDER));
                list = list.push(
                    ui::list_row(&look, format!("↳ {name}"))
                        .light()
                        .lead(worktree_lead)
                        .trailing(ui::icon_btn(
                            &look,
                            icons::SETTINGS,
                            "Choose project icon",
                            IconSize::Sm,
                            false,
                            Some(Msg::OpenProjectSettings(worktree.clone())),
                        ))
                        .on_press(Msg::UseFolder(worktree.clone())),
                );
            }
        }
    }
    if app.panes.is_empty() {
        list = list.push(
            ui::list_row(&look, "No sessions yet")
                .light()
                .secondary("Start one with New session."),
        );
    }
    for (i, pane) in app.panes.iter().enumerate() {
        list = list.push(session_row(app, &look, pane, i));
    }
    let foot = row![ui::btn(&look, ui::Kind::Ghost, "Add project")
        .icon(icons::PLUS)
        .size(ui::Size::Sm)
        .on_press(Msg::ToggleFolders)];
    ui::sidebar(&look, top.into(), list.into(), foot.into())
}

fn session_row<'a>(app: &'a App, look: &Look, pane: &'a Pane, i: usize) -> Element<'a, Msg> {
    let lead = if pane.kind == Agent::Shell {
        Lead::Icon(icons::TERMINAL)
    } else {
        let (letter, bg, fg) = mark(pane.kind, app.settings.theme);
        Lead::Element(ui::mark(look, letter, bg, fg, ui::tokens::ICON_XL))
    };
    let (word, tone) = state(pane);
    let ops = app
        .ops
        .snapshots
        .iter()
        .find(|snapshot| pane.agent_session.as_deref() == Some(snapshot.session_id.as_str()));
    let secondary = match ops {
        Some(snapshot) => {
            let agents = snapshot.running_agents;
            let plan = snapshot
                .plan
                .as_ref()
                .map(|(_, done, total)| format!("Plan {:.0}/{:.0}", done, total));
            match (plan, agents) {
                (Some(plan), agents) if agents > 0 => {
                    format!(
                        "{plan} · {agents} agent{}",
                        if agents == 1 { "" } else { "s" }
                    )
                }
                (Some(plan), _) => plan,
                (None, agents) if agents > 0 => {
                    format!(
                        "{agents} running agent{}",
                        if agents == 1 { "" } else { "s" }
                    )
                }
                (None, _) => String::new(),
            }
        }
        None => String::new(),
    };
    let mut item = ui::list_row(look, pane.name.clone())
        .light()
        .lead(lead)
        .trailing(ui::chip(look, tone, word).size(ui::ChipSize::Sm))
        .trailing(close_button(i, *look))
        .selected(i == app.focused)
        .raised_selection()
        .on_press(Msg::Focus(i));
    if let Some(progress) = app.todo_feed.get(&pane.snapshot.session) {
        item = item.secondary(crate::app::todo_feed::progress_line(progress));
    } else if !secondary.is_empty() {
        item = item.secondary(secondary);
    }
    item.into()
}

fn state(pane: &Pane) -> (String, Tone) {
    match pane.exit {
        Some(Some(0)) => ("Done".into(), Tone::Done),
        Some(Some(code)) => (format!("Exit {code}"), Tone::Error),
        Some(None) => ("Ended".into(), Tone::Muted),
        None if pane.offset > 0 => ("Scrolled".into(), Tone::Needs),
        None => match pane.activity {
            Some(RuleState::Blocked) => ("Needs you".into(), Tone::Needs),
            Some(RuleState::Working) => ("Working".into(), Tone::Accent),
            Some(RuleState::Idle) => ("Idle".into(), Tone::Muted),
            None => ("Live".into(), Tone::Accent),
        },
    }
}

/// The close button of a session: asks before closing.
pub(super) fn close_button<'a>(i: usize, look: impl Into<Look>) -> Element<'a, Msg> {
    let look = look.into();
    ui::icon_btn(
        &look,
        icons::CLOSE,
        "Close session",
        IconSize::Sm,
        false,
        Some(Msg::AskClose(i)),
    )
}
