//! The flat key and value tables of Params, Headers and form bodies.

use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::http_field::{self, CellStyle};
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

/// Which list of rows a table edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Table {
    /// Query parameters.
    Params,
    /// `:name` parts of the address; their keys follow the address.
    PathVariables,
    /// Request headers.
    Headers,
    /// `multipart/form-data` fields.
    Form,
    /// `x-www-form-urlencoded` fields.
    UrlEncoded,
}

impl Table {
    fn field(self) -> Option<&'static str> {
        match self {
            Table::Params => Some("params"),
            Table::PathVariables => Some("pathVariables"),
            Table::Headers => None,
            Table::Form | Table::UrlEncoded => Some("fields"),
        }
    }

    fn key_label(self) -> &'static str {
        if self == Table::Headers {
            "Header"
        } else {
            "Key"
        }
    }

    fn third(self) -> Option<&'static str> {
        match self {
            Table::PathVariables => None,
            Table::Form => Some("Type"),
            _ => Some("Description"),
        }
    }
}

const CHECK: f32 = 24.0;
const END: f32 = 24.0;
/// Under this pane width the description column is left out instead of being cut off.
pub(super) const SLIM: f32 = 330.0;

fn hint<'a>(look: &Look, label: &'static str) -> Element<'a, Msg> {
    ui::line(look, Role::Secondary, Ink::Text3, label).into()
}

pub(super) fn section_head<'a>(
    look: &Look,
    label: &'static str,
    action: Option<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let mut head =
        row![hint(look, label), Space::new().width(Length::Fill)].align_y(Vertical::Center);
    if let Some(action) = action {
        head = head.push(action);
    }
    container(head)
        .height(Length::Fixed(32.0))
        .padding(Padding {
            left: 10.0,
            right: ui::tokens::SP_H,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .into()
}

/// The Params section: query rows or their bulk text, then path variables.
pub(super) fn params<'a>(state: &'a HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
    let slim = width < SLIM;
    let toggle = ui::btn(
        look,
        Kind::Ghost,
        if state.params_bulk_edit {
            "Key-value edit"
        } else {
            "Bulk edit"
        },
    )
    .size(Size::Sm)
    .on_press(Msg::Http(HttpMsg::ToggleParamsBulkEdit));
    let mut content = column![section_head(look, "Query params", Some(toggle.into()))];
    if state.params_bulk_edit {
        content = content.push(http_field::area(
            look,
            "page:1\n//disabled:row",
            &state.bulk_editor,
            |action| Msg::Http(HttpMsg::SectionEdit(action)),
            Length::Fixed(130.0),
        ));
        return content.into();
    }
    let source = state.section_editor.text();
    content = content.push(table(state, look, &source, Table::Params, slim));
    let has_path = serde_json::from_str::<Value>(&source)
        .ok()
        .and_then(|root| {
            root["pathVariables"]
                .as_array()
                .map(|rows| !rows.is_empty())
        })
        .unwrap_or(false);
    if has_path {
        content = content
            .push(section_head(look, "Path variables", None))
            .push(table(state, look, &source, Table::PathVariables, slim));
    }
    content.into()
}

fn columns<'a>(cells: [Element<'a, Msg>; 3], third: bool) -> iced::widget::Row<'a, Msg> {
    let [key, value, last] = cells;
    let mut line = row![
        container(key).width(Length::FillPortion(3)).clip(true),
        container(value).width(Length::FillPortion(4)).clip(true),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Vertical::Center);
    if third {
        line = line.push(container(last).width(Length::FillPortion(3)).clip(true));
    }
    line
}

pub(super) fn head_row<'a>(look: &Look, labels: [&'static str; 3]) -> Element<'a, Msg> {
    let cell = |label| -> Element<'a, Msg> {
        container(ui::line(look, Role::Caption, Ink::Text3, label))
            .padding(Padding::from([0.0, ui::tokens::SP1]))
            .into()
    };
    container(columns(
        [cell(labels[0]), cell(labels[1]), cell(labels[2])],
        !labels[2].is_empty(),
    ))
    .height(Length::Fixed(24.0))
    .padding(Padding {
        left: CHECK + ui::tokens::SP2 + ui::tokens::SP1,
        right: END + ui::tokens::SP2,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

/// One read-only line under the same columns as the editable tables.
pub(in crate::view) fn read_row<'a>(look: &Look, cells: [String; 3], ink: Ink) -> Element<'a, Msg> {
    let cell = |text: String, role: Role| -> Element<'a, Msg> {
        container(http_kit::elided(look, role, ink, None, text))
            .padding(Padding::from([0.0, ui::tokens::SP1]))
            .into()
    };
    let [key, value, last] = cells;
    container(columns(
        [
            cell(key, Role::MonoSm),
            cell(value, Role::MonoSm),
            cell(last, Role::Secondary),
        ],
        true,
    ))
    .height(Length::Fixed(28.0))
    .padding(Padding {
        left: CHECK + ui::tokens::SP2 + ui::tokens::SP1,
        right: END + ui::tokens::SP2,
        ..Padding::ZERO
    })
    .align_y(Vertical::Center)
    .into()
}

/// An editable table over the rows of `table` found in `source`.
pub(super) fn table<'a>(
    state: &'a HttpState,
    look: &Look,
    source: &str,
    table: Table,
    slim: bool,
) -> Element<'a, Msg> {
    let parsed = serde_json::from_str::<Value>(source).unwrap_or(Value::Null);
    let rows = match table.field() {
        Some(field) => parsed.get(field),
        None => Some(&parsed),
    }
    .and_then(Value::as_array)
    .cloned()
    .unwrap_or_default();
    let third = table
        .third()
        .filter(|_| !slim || table == Table::Form)
        .unwrap_or("");
    let mut body = column![http_kit::ruled(
        look,
        head_row(look, [table.key_label(), "Value", third])
    )];
    let count = rows.len();
    for (index, value) in rows.into_iter().enumerate() {
        body = body.push(table_row(
            state,
            look,
            source,
            table,
            index,
            Some(&value),
            third,
        ));
    }
    if table != Table::PathVariables {
        body = body.push(table_row(state, look, source, table, count, None, third));
    }
    body.into()
}

fn table_row<'a>(
    state: &'a HttpState,
    look: &Look,
    source: &str,
    table: Table,
    index: usize,
    value: Option<&Value>,
    third: &str,
) -> Element<'a, Msg> {
    let blank = value.is_none();
    let get = |key: &str| {
        value
            .and_then(|value| value[key].as_str())
            .unwrap_or("")
            .to_owned()
    };
    let enabled = value.is_none_or(|value| value["enabled"].as_bool().unwrap_or(true));
    let row_id = format!("{}:{index}", table.field().unwrap_or("headers"));
    let hovered = state.hovered_key_value.as_deref() == Some(row_id.as_str());
    let cell = |placeholder: &'static str,
                value: &str,
                mono: bool,
                field: &'static str,
                editable: bool| {
        let id = format!("kv:{row_id}:{field}");
        let style = CellStyle {
            mono,
            off: !enabled,
            ..CellStyle::default()
        };
        let editing = state.editing_cell.as_deref() == Some(id.as_str());
        let cell_look = *look;
        let source = source.to_owned();
        let row_id = row_id.clone();
        let shown = value.to_owned();
        let known = state.known_variables.clone();
        let input = move || {
            let on_input = editable.then(|| {
                let source = source.clone();
                let id = format!("kv:{row_id}:{field}");
                Box::new(move |text| {
                    Msg::Http(HttpMsg::TypeCell(
                        id.clone(),
                        patch(&source, table, index, field, text),
                    ))
                }) as Box<dyn Fn(String) -> Msg + 'a>
            });
            http_field::cell_with_id(
                &cell_look,
                placeholder,
                &shown,
                &known,
                style,
                on_input,
                Some(format!("kv:{row_id}:{field}")),
            )
        };
        let field = if editing {
            input()
        } else {
            http_field::fitted_cell(
                look,
                value.to_owned(),
                style,
                Msg::Http(HttpMsg::EditCell(id.clone())),
                input,
            )
        };
        let role = if mono { Role::MonoSm } else { Role::Secondary };
        crate::view::http_code::hoverable(state, look, field, id, value, role, ui::tokens::SP1)
    };
    let check: Element<'a, Msg> = if blank || table == Table::PathVariables {
        Space::new().into()
    } else {
        let source = source.to_owned();
        ui::check(look, "", enabled, move |next| {
            Msg::Http(HttpMsg::SetSectionData(patch(
                &source,
                table,
                index,
                "enabled",
                next.to_string(),
            )))
        })
    };
    let key = cell(
        if blank { table.key_label() } else { "" },
        &get("key"),
        true,
        "key",
        table != Table::PathVariables,
    );
    let file = table == Table::Form && get("type") == "file";
    let content: Element<'a, Msg> = if file {
        let chosen = get("value");
        let label = chosen
            .rsplit(['/', '\\'])
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("Choose file…")
            .to_owned();
        http_buttons::quiet(
            look,
            Some(ui::icons::FILE),
            label,
            None,
            false,
            Msg::Http(HttpMsg::PickFormFile(index)),
        )
    } else {
        cell(
            if blank { "Value" } else { "" },
            &get("value"),
            true,
            "value",
            true,
        )
    };
    let last: Element<'a, Msg> = if table == Table::Form {
        if blank {
            Space::new().into()
        } else {
            http_buttons::quiet(
                look,
                None,
                if file { "File" } else { "Text" },
                None,
                false,
                Msg::Http(HttpMsg::SetSectionData(patch(
                    source,
                    table,
                    index,
                    "type",
                    if file { "text" } else { "file" }.to_owned(),
                ))),
            )
        }
    } else {
        cell("", &get("description"), false, "description", true)
    };
    let delete: Element<'a, Msg> = if !blank && hovered && table != Table::PathVariables {
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Delete row",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::SetSectionData(remove(
                source, table, index,
            )))),
        )
    } else {
        Space::new().into()
    };
    let line = row![
        container(check).center_x(Length::Fixed(CHECK)),
        columns([key, content, last], !third.is_empty()),
        container(delete).center_x(Length::Fixed(END)),
    ]
    .padding(Padding {
        left: ui::tokens::SP1,
        ..Padding::ZERO
    })
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    ui::hover_area(
        http_kit::ruled(
            look,
            container(line)
                .height(Length::Fixed(30.0))
                .align_y(Vertical::Center),
        ),
        Msg::Http(HttpMsg::HoverKeyValue(Some(row_id))),
        Msg::Http(HttpMsg::HoverKeyValue(None)),
    )
}

fn rows_of(root: &mut Value, table: Table) -> Option<&mut Vec<Value>> {
    match table.field() {
        Some(field) => root.get_mut(field),
        None => Some(root),
    }
    .and_then(Value::as_array_mut)
}

/// Sets one field of a row; typing anywhere in the last, empty line makes a new row.
fn patch(source: &str, table: Table, index: usize, field: &str, text: String) -> String {
    let Ok(mut root) = serde_json::from_str::<Value>(source) else {
        return source.to_owned();
    };
    let Some(rows) = rows_of(&mut root, table) else {
        return source.to_owned();
    };
    if index == rows.len() {
        rows.push(serde_json::json!({"key":"","value":"","description":"","enabled":true}));
    }
    let Some(row) = rows.get_mut(index) else {
        return source.to_owned();
    };
    row[field] = if field == "enabled" {
        Value::Bool(text == "true")
    } else {
        Value::String(text)
    };
    root.to_string()
}

fn remove(source: &str, table: Table, index: usize) -> String {
    let Ok(mut root) = serde_json::from_str::<Value>(source) else {
        return source.to_owned();
    };
    if let Some(rows) = rows_of(&mut root, table) {
        if index < rows.len() {
            rows.remove(index);
        }
    }
    root.to_string()
}
