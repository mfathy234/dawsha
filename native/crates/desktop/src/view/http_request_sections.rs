//! Builds the compact Params, Authorization, Headers, Body, Scripts and Settings editors.

use crate::app::http::{HttpMsg, HttpState, RequestSection};
use crate::app::Msg;
use crate::ui::{self, Kind, Look, Size};
use iced::widget::{column, row};
use iced::{Element, Length};

/// Draws the selected request editor section.
pub(super) fn request_section<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let sections = [
        (RequestSection::Params, "Params"),
        (RequestSection::Authorization, "Authorization"),
        (RequestSection::Headers, "Headers"),
        (RequestSection::Body, "Body"),
        (RequestSection::Scripts, "Scripts"),
        (RequestSection::Settings, "Settings"),
        (RequestSection::History, "History"),
    ];
    let tabs = sections
        .into_iter()
        .map(|(section, label)| {
            let label = if section == RequestSection::Headers {
                format!("Headers {}", state.header_count)
            } else {
                label.to_owned()
            };
            ui::tab(
                label,
                state.request_tab == section,
                Msg::Http(HttpMsg::SetRequestSection(section)),
            )
        })
        .collect();
    let content = match state.request_tab {
        RequestSection::Scripts => script_section(state, look),
        RequestSection::History => history_section(state, look),
        _ => ui::code_editor(
            look,
            &state.section_editor,
            |action| Msg::Http(HttpMsg::SectionEdit(action)),
            320.0,
        ),
    };
    column![ui::tabs(look, false, tabs), content]
        .spacing(ui::tokens::SP2)
        .width(Length::Fill)
        .into()
}

fn script_section<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    column![
        row![
            ui::btn(
                look,
                if state.script_phase {
                    Kind::Primary
                } else {
                    Kind::Default
                },
                "Pre-request"
            )
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::ScriptPhase(true))),
            ui::btn(
                look,
                if state.script_phase {
                    Kind::Default
                } else {
                    Kind::Primary
                },
                "Post-response"
            )
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::ScriptPhase(false))),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::code_editor(
            look,
            &state.script_editor,
            |action| Msg::Http(HttpMsg::ScriptEdit(action)),
            320.0,
        ),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn history_section<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    let mut found = false;
    for (index, entry) in state.history.iter().enumerate().rev() {
        if entry.get("requestId").and_then(serde_json::Value::as_str) == state.request_id.as_deref()
        {
            found = true;
            let response = entry.get("response").unwrap_or(&serde_json::Value::Null);
            let status = response
                .get("status")
                .map_or_else(|| "Failed".to_owned(), serde_json::Value::to_string);
            rows = rows.push(
                ui::list_row(look, format!("Call {}  {status}", index + 1))
                    .compact()
                    .on_press(Msg::Http(HttpMsg::SelectHistory(index))),
            );
        }
    }
    if !found {
        rows = rows.push(ui::empty_line(look, "Nothing sent for this request yet."));
    }
    rows.into()
}
