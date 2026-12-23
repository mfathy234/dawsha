//! The open set's variables: one line each, or two where the columns would hide the names.

use crate::app::http::env_page::{variables, EnvMsg};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::http_field::{self, CellStyle};
use crate::ui::{self, http_buttons, http_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

use super::msg;

const CHECK: f32 = 28.0;
const KIND: f32 = 72.0;
const END: f32 = 28.0;

fn columns<'a>(cells: [Element<'a, Msg>; 6]) -> iced::widget::Row<'a, Msg> {
    let [check, key, kind, shared, current, end] = cells;
    row![
        container(check).center_x(Length::Fixed(CHECK)),
        container(key).width(Length::FillPortion(3)),
        container(kind).width(Length::Fixed(KIND)),
        container(shared).width(Length::FillPortion(4)),
        container(current).width(Length::FillPortion(4)),
        container(end).center_x(Length::Fixed(END)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center)
}

pub(super) fn table<'a>(state: &'a HttpState, look: &Look, narrow: bool) -> Element<'a, Msg> {
    let head = |label: &'static str| -> Element<'a, Msg> {
        container(http_kit::elided(
            look,
            Role::Caption,
            Ink::Text3,
            None,
            label,
        ))
        .padding(Padding::from([0.0, ui::tokens::SP1]))
        .into()
    };
    let titles = if narrow {
        row![
            Space::new().width(Length::Fixed(CHECK)),
            container(head("Variable")).width(Length::FillPortion(2)),
            container(head("Current value")).width(Length::FillPortion(3)),
            Space::new().width(Length::Fixed(END)),
        ]
        .spacing(ui::tokens::SP2)
    } else {
        columns([
            Space::new().into(),
            head("Variable"),
            head("Type"),
            head("Shared value"),
            head("Current value"),
            Space::new().into(),
        ])
    };
    let mut body = column![http_kit::ruled(
        look,
        container(titles)
            .height(Length::Fixed(24.0))
            .align_y(Vertical::Center),
    )];
    let rows = variables(state).map(Vec::as_slice).unwrap_or_default();
    for (index, value) in rows.iter().enumerate() {
        body = body.push(line(state, look, index, Some(value), narrow));
    }
    body = body.push(line(state, look, rows.len(), None, narrow));
    body.into()
}

fn line<'a>(
    state: &'a HttpState,
    look: &Look,
    index: usize,
    value: Option<&Value>,
    narrow: bool,
) -> Element<'a, Msg> {
    let get = |key: &str| {
        value
            .and_then(|value| value[key].as_str())
            .unwrap_or("")
            .to_owned()
    };
    let blank = value.is_none();
    let secret = get("type") == "secret";
    let enabled = value.is_none_or(|value| value["enabled"].as_bool().unwrap_or(true));
    let cell = |placeholder: &'static str, field: &'static str, secure: bool| {
        let id = format!("env:{index}:{field}");
        let style = CellStyle {
            mono: true,
            off: !enabled,
            secure,
            ..CellStyle::default()
        };
        let editing = state.editing_cell.as_deref() == Some(id.as_str());
        let cell_look = *look;
        let text = get(field);
        let shown = text.clone();
        let name = id.clone();
        let input = move || {
            http_field::cell_with_id(
                &cell_look,
                placeholder,
                &shown,
                &[],
                style,
                Some(Box::new(move |text| msg(EnvMsg::Cell(index, field, text)))),
                Some(name.clone()),
            )
        };
        if editing {
            input()
        } else {
            http_field::fitted_cell(look, text, style, Msg::Http(HttpMsg::EditCell(id)), input)
        }
    };
    let check: Element<'a, Msg> = if blank {
        Space::new().into()
    } else {
        ui::check(look, "", enabled, move |on| msg(EnvMsg::Toggle(index, on)))
    };
    let kind: Element<'a, Msg> = if blank {
        Space::new().into()
    } else {
        ui::tip_on(
            look,
            http_buttons::quiet(
                look,
                None,
                if secret { "secret" } else { "default" },
                None,
                false,
                msg(EnvMsg::ToggleSecret(index)),
            ),
            if secret {
                "Make this a plain variable"
            } else {
                "Make this a secret, kept on this computer only"
            },
        )
    };
    let shared: Element<'a, Msg> = if secret {
        container(http_kit::elided(
            look,
            Role::Secondary,
            Ink::Text3,
            None,
            "not shared",
        ))
        .padding(Padding::from([0.0, ui::tokens::SP1]))
        .into()
    } else {
        cell("", "sharedValue", false)
    };
    let end: Element<'a, Msg> = if blank {
        Space::new().into()
    } else {
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Delete variable",
            ui::IconSize::Sm,
            false,
            Some(msg(EnvMsg::AskDelete(index))),
        )
    };
    let name = cell(if blank { "Name" } else { "" }, "key", false);
    let current = cell("", "currentValue", secret && !state.env_reveal);
    if !narrow {
        return http_kit::ruled(
            look,
            container(columns([check, name, kind, shared, current, end]))
                .height(Length::Fixed(30.0))
                .align_y(Vertical::Center),
        );
    }
    let first = row![
        container(check).center_x(Length::Fixed(CHECK)),
        container(name)
            .width(Length::FillPortion(2))
            .padding(Padding::from([0.0, ui::tokens::SP1])),
        container(current).width(Length::FillPortion(3)),
        container(end).center_x(Length::Fixed(END)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    if blank {
        return http_kit::ruled(
            look,
            container(first)
                .height(Length::Fixed(30.0))
                .align_y(Vertical::Center),
        );
    }
    let second = row![
        Space::new().width(Length::Fixed(CHECK)),
        row![
            kind,
            Space::new().width(Length::Fill),
            ui::line(look, Role::Caption, Ink::Text3, "Shared"),
        ]
        .align_y(Vertical::Center)
        .width(Length::FillPortion(2)),
        container(shared).width(Length::FillPortion(3)),
        Space::new().width(Length::Fixed(END)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    http_kit::ruled(
        look,
        container(column![first, second])
            .height(Length::Fixed(58.0))
            .align_y(Vertical::Center),
    )
}
