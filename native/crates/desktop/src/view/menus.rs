//! The popover menus under the top bar: the folder menu and the Resume menu.

use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::theme::{Palette, RADIUS_POP, TOP_ROW};
use iced::widget::{button, column, container, mouse_area, row, stack, text, Column, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

use super::widgets::{control, mark_view, row_style};

/// The Resume menu: saved Claude Code and Codex sessions for the current folder.
pub(super) fn resume_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let theme = app.settings.theme;
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    let mut list = Column::new().spacing(2);
    list = list.push(text(format!("Resume in {folder}")).size(11).color(p.text3));
    match &app.resumable {
        None => list = list.push(text("Looking for sessions…").size(12).color(p.text2)),
        Some(found) if found.is_empty() => {
            let hint = if app.settings.folder.is_some() {
                "No Claude Code, Codex or Antigravity sessions were saved in this folder yet."
            } else {
                "Choose a folder first: sessions are listed per folder."
            };
            list = list.push(text(hint).size(12).color(p.text2));
        }
        Some(found) => {
            for session in found {
                let kind = match session.agent {
                    dawsha_agents::scan::Agent::Claude => Kind::Claude,
                    dawsha_agents::scan::Agent::Codex => Kind::Codex,
                    dawsha_agents::scan::Agent::Agy => Kind::Antigravity,
                };
                let item = row![
                    mark_view(kind, theme),
                    text(session.title.clone())
                        .size(13)
                        .color(p.text)
                        .width(Length::Fill),
                    text(ago(session.modified)).size(11).color(p.text3),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center);
                list = list.push(
                    button(item)
                        .width(Length::Fill)
                        .padding(Padding::from([5.0, 8.0]))
                        .style(move |_, status| row_style(p, status, false))
                        .on_press(Msg::Resume(session.clone())),
                );
            }
        }
    }
    popover(
        list.width(Length::Fixed(460.0)),
        196.0,
        Msg::ToggleResume,
        p,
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

/// A menu card under the top bar at `left`; a click outside it sends `close`.
pub(super) fn popover<'a>(
    content: Column<'a, Msg>,
    left: f32,
    close: Msg,
    p: Palette,
) -> Element<'a, Msg> {
    let card = container(content)
        .padding(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.pop)),
            text_color: Some(p.text),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_POP.into(),
            },
            shadow: iced::Shadow {
                color: Color {
                    a: 0.35,
                    ..Color::BLACK
                },
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..container::Style::default()
        });
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(close);
    let placed = container(card).padding(Padding {
        top: TOP_ROW - 4.0,
        left,
        right: 0.0,
        bottom: 0.0,
    });
    stack![backdrop, placed].into()
}

/// The folder menu: recent folders and the system picker, under the top bar's folder button.
pub(super) fn folder_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let current = app.settings.folder.as_deref();
    let mut list = Column::new().spacing(2);
    list = list.push(text("New sessions start in").size(11).color(p.text3));
    for folder in &app.settings.recent_folders {
        let on = current.is_some_and(|c| crate::recent::same(c, folder));
        let item = column![
            text(crate::recent::label(folder)).size(13).color(p.text),
            text(folder.clone()).size(11).color(p.text3),
        ];
        list = list.push(
            button(item)
                .width(Length::Fill)
                .padding(Padding::from([4.0, 8.0]))
                .style(move |_, status| row_style(p, status, on))
                .on_press(Msg::UseFolder(folder.clone())),
        );
    }
    if app.settings.recent_folders.is_empty() {
        list = list.push(text("No folders yet.").size(12).color(p.text2));
    }
    list = list.push(
        button(text("Choose a folder…").size(13))
            .width(Length::Fill)
            .padding(Padding::from([5.0, 8.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::PickFolder),
    );
    let card = container(list.width(Length::Fixed(320.0)))
        .padding(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.pop)),
            text_color: Some(p.text),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_POP.into(),
            },
            shadow: iced::Shadow {
                color: Color {
                    a: 0.35,
                    ..Color::BLACK
                },
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..container::Style::default()
        });
    // A click outside the menu closes it.
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Msg::ToggleFolders);
    let placed = container(card).padding(Padding {
        top: TOP_ROW - 4.0,
        left: 96.0,
        right: 0.0,
        bottom: 0.0,
    });
    stack![backdrop, placed].into()
}
