//! The Mini window's New session form: a project, an agent and an optional first message.

use crate::app::{mini_agents, App, MiniMsg, Msg, StartForm};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::widget::{column, row, Column};
use iced::Element;

fn send(message: MiniMsg) -> Msg {
    Msg::Mini(message)
}

pub(super) fn start_form(app: &App, look: &Look, form: &StartForm) -> Element<'static, Msg> {
    let name_of = |folder: &str| {
        app.settings
            .project_names
            .get(folder)
            .cloned()
            .unwrap_or_else(|| crate::recent::label(folder))
    };
    let chosen = form
        .folder
        .as_deref()
        .map_or_else(|| "Choose a project".to_string(), name_of);
    let agents = mini_agents();
    let project = ui::btn(look, Kind::Default, ui::fit_text(&chosen, 34))
        .icon(icons::FOLDER)
        .fill()
        .on_press(send(MiniMsg::StartProjects));
    let mut body = column![ui::tc(look, Role::Caption, Ink::Text3, "Project"), project]
        .spacing(ui::tokens::SP2);
    if form.projects_open {
        body = body.push(
            app.settings
                .recent_folders
                .iter()
                .fold(Column::new(), |list, folder| {
                    list.push(
                        ui::list_row(look, name_of(folder))
                            .light()
                            .compact()
                            .selected(form.folder.as_ref() == Some(folder))
                            .on_press(send(MiniMsg::StartFolder(folder.clone()))),
                    )
                }),
        );
    }
    let picks = ui::segmented(
        look,
        ui::SegStyle::Quiet,
        true,
        agents
            .iter()
            .map(|kind| {
                ui::segment(
                    kind.label(),
                    *kind == form.agent,
                    send(MiniMsg::StartAgent(*kind)),
                )
            })
            .collect(),
    );
    let note = if app.settings.recent_folders.is_empty() && form.folder.is_none() {
        "Add a project in Dawsha first."
    } else if agents.is_empty() {
        "No agent is installed."
    } else {
        ""
    };
    let ready = form.folder.is_some() && !agents.is_empty();
    body = body
        .push(ui::tc(look, Role::Caption, Ink::Text3, "Agent"))
        .push(picks)
        .push(
            ui::field(look, "First message (optional)", form.text.clone())
                .on_input(|text| send(MiniMsg::StartText(text)))
                .on_submit(send(MiniMsg::StartSubmit)),
        );
    if !note.is_empty() {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text3, note));
    }
    body.push(
        row![
            ui::btn(look, Kind::Ghost, "Cancel").on_press(Msg::MiniSelect(None)),
            iced::widget::Space::new().width(iced::Length::Fill),
            ui::btn(look, Kind::Primary, "Start")
                .on_press_maybe(ready.then(|| send(MiniMsg::StartSubmit))),
        ]
        .spacing(ui::tokens::SP2),
    )
    .into()
}
