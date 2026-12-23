//! The containers on this computer and the environment variable names.

use super::services::{act, note, view_act};
use super::services_table::SIDE;
use super::services_table::{cell, filled, head_word, table, ROW_HEIGHT};
use crate::app::{App, Msg};
use crate::services_pages::{env_keys, env_page_count, env_slice};
use crate::services_ui::Msg as ServicesMsg;
use crate::services_view::ViewMsg;
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

const NO_KEYS: &str = "No variables found in project .env files.";
const NAMES_ONLY: &str = "Only variable names are compared. Values stay in the files.";

/// The containers on this computer; pressing one follows its log.
pub(super) fn containers<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let state = &app.services;
    if state.containers.is_empty() {
        let words = state.docker_error.clone().unwrap_or_else(|| {
            if state.containers_busy {
                "Reading local resources…".to_string()
            } else {
                "No containers found on this computer.".to_string()
            }
        });
        return filled(note(&look, words));
    }
    let head = row![
        head_word(&look, "Container", Length::FillPortion(3)),
        head_word(&look, "Image", Length::FillPortion(3)),
        head_word(&look, "State", Length::Fixed(114.0)),
        head_word(&look, "Ports", Length::FillPortion(3)),
        head_word(&look, "Output", Length::Fixed(132.0)),
    ]
    .spacing(ui::tokens::SP4);
    let rows = state.containers.iter().fold(Column::new(), |rows, item| {
        let selected = state.container_id.as_deref() == Some(item.id.as_str());
        let fit = |role, ink, words: String| {
            container(ui::fit_line(&look, role, ink, words))
                .width(Length::FillPortion(3))
                .clip(true)
        };
        let ports = if item.ports.is_empty() {
            "—".to_string()
        } else {
            item.ports.clone()
        };
        let ink = if item.state == "running" {
            Ink::Accent
        } else {
            Ink::Needs
        };
        let follow = view_act(ViewMsg::FollowContainer(item.id.clone()));
        let output = ui::btn(
            &look,
            Kind::Default,
            if selected { "Following" } else { "Logs" },
        )
        .size(Size::Sm)
        .icon(icons::READING)
        .on_press(follow.clone());
        let line = row![
            fit(Role::CardTitle, Ink::Text, item.name.clone()),
            fit(Role::Body, Ink::Text, item.image.clone()),
            cell(ui::state_word(&look, ink, item.state.clone()), 114.0),
            fit(Role::MonoSm, Ink::Text2, ports),
            cell(output, 132.0),
        ]
        .spacing(ui::tokens::SP4)
        .align_y(Vertical::Center);
        rows.push(ui::table_row(
            &look,
            line,
            ROW_HEIGHT,
            SIDE,
            selected,
            Some(follow),
        ))
        .push(ui::seam(&look))
    });
    table(&look, head.into(), SIDE, rows)
}

/// Variable names against each `.env` file; values are never read into the screen.
pub(super) fn environments<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let state = &app.services;
    let Some(found) = state.discovered.as_ref() else {
        let words = state
            .error
            .clone()
            .unwrap_or_else(|| "Reading local resources…".to_string());
        return filled(note(&look, words));
    };
    let keys = env_keys(&found.environments);
    let mut page = column![note(&look, NAMES_ONLY)]
        .width(Length::Fill)
        .height(Length::Fill);
    if keys.is_empty() {
        let words = found
            .env_error
            .clone()
            .unwrap_or_else(|| NO_KEYS.to_string());
        return page.push(note(&look, words)).into();
    }
    if let Some(error) = &found.env_error {
        page = page.push(note(&look, error.clone()));
    }
    let pages = env_page_count(keys.len());
    let current = state.env_page.min(pages - 1);
    if pages > 1 {
        let step = |label: &'static str, to: Option<usize>| {
            ui::btn(&look, Kind::Default, label)
                .size(Size::Sm)
                .on_press_maybe(to.map(|page| act(ServicesMsg::EnvPage(page))))
        };
        let pager = row![
            step("Previous", current.checked_sub(1)),
            ui::t(
                &look,
                Role::Body,
                format!("Page {} of {pages}", current + 1)
            ),
            step("Next", (current + 1 < pages).then_some(current + 1)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        page = page.push(container(pager).padding([ui::tokens::SP2, ui::tokens::SP4]));
    }
    let wide = |words: String, ink| {
        container(ui::fit_line(&look, Role::Body, ink, words))
            .width(Length::Fill)
            .clip(true)
    };
    let head = found
        .environments
        .iter()
        .fold(
            row![wide("Variable".to_string(), Ink::Text2)],
            |head, file| head.push(wide(file.file.clone(), Ink::Text2)),
        )
        .spacing(ui::tokens::SP4);
    let rows = env_slice(&keys, current)
        .iter()
        .fold(Column::new(), |rows, key| {
            let line = found
                .environments
                .iter()
                .fold(row![wide(key.clone(), Ink::Text)], |line, file| {
                    line.push(if file.keys.contains(key) {
                        wide("Defined".to_string(), Ink::Text)
                    } else {
                        wide("Missing".to_string(), Ink::Text3)
                    })
                })
                .spacing(ui::tokens::SP4);
            rows.push(ui::table_row(&look, line, 44.0, SIDE, false, None))
                .push(ui::seam(&look))
        });
    page.push(table(&look, head.into(), SIDE, rows)).into()
}
