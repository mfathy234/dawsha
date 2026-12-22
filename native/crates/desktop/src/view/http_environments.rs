//! Draws environment selection and shared environment variables.

use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};
use serde_json::Value;

use super::http_request_sections::read_row;
use super::http_support::{action, cookie_panel, variable_value};

/// Draws environment selection and delete actions.
pub(super) fn environment_picker(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    if state.workspace.is_none() {
        return ui::tc(look, Role::Label, Ink::Text2, "No environment").into();
    }
    let mut picker = row![
        ui::tc(look, Role::Label, Ink::Text2, "Environment"),
        action("No environment", HttpMsg::SetEnvironment(None), look)
    ]
    .spacing(ui::tokens::SP2);
    if let Some(environments) = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("environments"))
        .and_then(Value::as_array)
    {
        for environment in environments {
            let id = environment
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let name = environment
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Environment");
            picker = picker.push(action(
                name,
                HttpMsg::SetEnvironment(Some(id.clone())),
                look,
            ));
            picker = picker.push(action("Delete…", HttpMsg::AskDeleteEnvironment(id), look));
        }
    }
    picker.wrap().into()
}

/// Builds the environment page from the loaded workspace values.
pub(super) fn environment_page(
    state: &HttpState,
    look: &Look,
) -> iced::widget::Column<'static, Msg> {
    let mut page = column![row![
        ui::tc(look, Role::SectionTitle, Ink::Text, "Environments"),
        Space::new().width(Length::Fill),
        environment_picker(state, look),
    ]
    .spacing(ui::tokens::SP3)
    .wrap(),]
    .spacing(ui::tokens::SP4);
    if let Some(workspace) = &state.workspace {
        page = page.push(variable_section(look, "Globals", workspace.get("globals")));
        if let Some(environments) = workspace.get("environments").and_then(Value::as_array) {
            for environment in environments {
                let name = environment
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Environment");
                let active = environment.get("id").and_then(Value::as_str)
                    == workspace.get("activeEnvironmentId").and_then(Value::as_str);
                let title = if active {
                    format!("{name} · active")
                } else {
                    name.to_owned()
                };
                page = page.push(variable_section(look, &title, environment.get("variables")));
            }
        }
    } else {
        page = page.push(ui::empty_line(
            look,
            "Load the HTTP workspace to see environments.",
        ));
    }
    page = page.push(cookie_panel(state, look));
    page
}

fn variable_section(look: &Look, title: &str, values: Option<&Value>) -> Element<'static, Msg> {
    let mut rows = column![];
    let values = values
        .and_then(Value::as_array)
        .filter(|rows| !rows.is_empty());
    for value in values.into_iter().flatten() {
        let key = value["key"].as_str().unwrap_or("").to_owned();
        rows = rows.push(http_kit::ruled(
            look,
            read_row(
                look,
                [
                    key,
                    variable_value(value, "value"),
                    variable_value(value, "currentValue"),
                ],
                Ink::Text,
            ),
        ));
    }
    if values.is_none() {
        rows = rows.push(ui::empty_line(look, "No variables."));
    }
    ui::section(look, title, None, rows)
}
