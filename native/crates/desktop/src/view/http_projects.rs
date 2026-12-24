//! The tree of every project's collections.

use crate::app::http::projects::{AllProjects, ProjectsMsg};
use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Element, Length};

fn send(message: ProjectsMsg) -> Msg {
    Msg::Http(HttpMsg::Projects(message))
}

fn name(folder: Option<&str>) -> String {
    folder.map_or_else(
        || "Personal".to_owned(),
        |folder| {
            std::path::Path::new(folder)
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or(folder)
                .to_owned()
        },
    )
}

pub(super) fn tree<'a>(all: &AllProjects, search: &str, look: &Look) -> Element<'a, Msg> {
    let needle = search.trim().to_lowercase();
    let matches = |name: &str| needle.is_empty() || name.to_lowercase().contains(&needle);
    let back = ui::btn(look, ui::Kind::Ghost, "Back to this project")
        .size(ui::Size::Sm)
        .on_press(send(ProjectsMsg::Show(false)));
    let mut list = column![back].spacing(ui::tokens::SP_H);
    if all.loading {
        list = list.push(ui::empty_line(look, "Reading the projects…"));
    }
    for project in &all.projects {
        let found = project
            .collections
            .iter()
            .any(|collection| collection.requests.iter().any(|item| matches(&item.2)));
        if !needle.is_empty() && !found {
            continue;
        }
        let open = !needle.is_empty() || all.open.contains(&project.folder);
        let chevron = if open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        };
        list = list.push(http_kit::tree_row(
            look,
            row![
                ui::icon_sized(chevron, 12.0, look.p.text3),
                http_kit::elided(
                    look,
                    Role::Body,
                    Ink::Text,
                    Some(ui::fonts::ui_medium()),
                    name(project.folder.as_deref())
                ),
            ]
            .spacing(6)
            .align_y(Vertical::Center),
            false,
            ui::tokens::SP2,
            send(ProjectsMsg::Toggle(project.folder.clone())),
        ));
        if !open {
            continue;
        }
        if project.collections.is_empty() {
            list = list.push(
                container(ui::line(look, Role::Caption, Ink::Text3, "No collections"))
                    .padding([2.0, ui::tokens::SP5]),
            );
        }
        for collection in &project.collections {
            if !needle.is_empty() && !collection.requests.iter().any(|item| matches(&item.2)) {
                continue;
            }
            list = list.push(
                container(http_kit::elided(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    None,
                    collection.name.clone(),
                ))
                .padding([2.0, ui::tokens::SP5]),
            );
            for (id, method, request) in collection.requests.iter().filter(|item| matches(&item.2))
            {
                list = list.push(http_kit::tree_row(
                    look,
                    row![
                        container(http_kit::method_word(look, method)).width(Length::Fixed(36.0)),
                        http_kit::elided(look, Role::Body, Ink::Text, None, request.clone()),
                    ]
                    .spacing(ui::tokens::SP2)
                    .align_y(Vertical::Center),
                    false,
                    ui::tokens::SP2 + 28.0,
                    send(ProjectsMsg::Open(
                        project.folder.clone(),
                        collection.id.clone(),
                        id.clone(),
                    )),
                ));
            }
        }
    }
    list.into()
}
