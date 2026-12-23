//! The variables in the request address: one chip each, and a card with the value and where it comes from.

use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, text::Wrapping};
use iced::{Element, Length};
use serde_json::Value;

/// Where a name is defined, as the card says it.
struct Found {
    value: Option<String>,
    scope: String,
    /// The environment to edit, `Some(None)` for Globals, nothing when the card cannot lead there.
    edit: Option<(Option<String>, String)>,
}

fn entry<'a>(variables: &'a Value, name: &str) -> Option<&'a Value> {
    variables
        .as_array()?
        .iter()
        .find(|variable| variable["key"] == name && variable["enabled"] != false)
}

fn shown(variable: &Value) -> String {
    let current = super::http_support::variable_value(variable, "currentValue");
    if current.is_empty() {
        super::http_support::variable_value(variable, "sharedValue")
    } else {
        current
    }
}

fn find(state: &HttpState, name: &str) -> Found {
    if name.starts_with('$') {
        return Found {
            value: None,
            scope: "Built in, a new value for each send".to_owned(),
            edit: None,
        };
    }
    let workspace = state.workspace.as_ref();
    let environment = workspace.and_then(|workspace| {
        let active = workspace["activeEnvironmentId"].as_str()?;
        workspace["environments"]
            .as_array()?
            .iter()
            .find(|environment| environment["id"] == active)
    });
    let id = environment.and_then(|e| e["id"].as_str().map(str::to_owned));
    let label = environment.and_then(|e| e["name"].as_str());
    if let (Some(environment), Some(label)) = (environment, label) {
        if let Some(variable) = entry(&environment["variables"], name) {
            return Found {
                value: Some(shown(variable)),
                scope: format!("From the {label} environment"),
                edit: Some((id, "Edit".to_owned())),
            };
        }
    }
    let collection = workspace.and_then(|workspace| {
        workspace["collections"]
            .as_array()?
            .iter()
            .find(|c| c["id"].as_str() == state.collection_id.as_deref())
    });
    if let Some(variable) = collection.and_then(|c| entry(&c["variables"], name)) {
        return Found {
            value: Some(shown(variable)),
            scope: "From the collection".to_owned(),
            edit: None,
        };
    }
    if let Some(variable) = workspace.and_then(|w| entry(&w["globals"], name)) {
        return Found {
            value: Some(shown(variable)),
            scope: "From globals".to_owned(),
            edit: Some((None, "Edit".to_owned())),
        };
    }
    let target = label.map_or_else(|| "Globals".to_owned(), str::to_owned);
    Found {
        value: None,
        scope: "Not defined".to_owned(),
        edit: Some((id, format!("Add to {target}"))),
    }
}

fn card<'a>(state: &HttpState, look: &Look, name: &str) -> Element<'a, Msg> {
    let found = find(state, name);
    let mut body = column![
        ui::line(look, Role::Label, Ink::Text, format!("{{{{{name}}}}}")),
        ui::line(look, Role::Caption, Ink::Text3, found.scope),
    ]
    .spacing(ui::tokens::SP1);
    if let Some(value) = found.value {
        body = body.push(
            ui::tc(look, Role::MonoSm, Ink::Text2, value)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
        );
    }
    if let Some((environment, words)) = found.edit {
        body = body.push(
            ui::btn(look, Kind::Default, words)
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::EditVariable(environment))),
        );
    }
    ui::menu(look, 280.0, vec![body.padding(ui::tokens::SP2).into()])
}

/// The chips under the address, when it holds any variable.
pub(super) fn chips<'a>(state: &HttpState, look: &Look) -> Option<Element<'a, Msg>> {
    let mut names: Vec<String> = Vec::new();
    for (token, variable) in
        ui::http_field::variable_parts(&state.request_url, &state.known_variables)
    {
        let name = token.trim_start_matches('{').trim_end_matches('}').trim();
        if variable.is_some() && !names.iter().any(|seen| seen == name) {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() {
        return None;
    }
    let mut line = row![ui::line(look, Role::Caption, Ink::Text3, "Variables")]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    for name in names {
        let open = state.variable_card.as_deref() == Some(name.as_str());
        let anchor = ui::btn(look, Kind::Ghost, ui::fit_text(&name, 20))
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::VariableCard(
                (!open).then(|| name.clone()),
            )));
        line = line.push(ui::hung_menu(
            anchor,
            open.then(|| card(state, look, &name)),
            Msg::Http(HttpMsg::VariableCard(None)),
        ));
    }
    Some(http_kit::strip(line))
}
