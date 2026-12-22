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
