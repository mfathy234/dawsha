//! The Environments page: the list of variable sets and the table of the open one.

#[path = "http_matrix.rs"]
mod matrix;

use crate::app::http::env_page::{variables, EnvMsg};
use crate::app::http::matrix::MatrixMsg;
use crate::app::http::{HttpMsg, HttpState};
use crate::app::{App, Msg};
use crate::ui::http_field::{self, CellStyle};
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

use super::http_side::{import_menu, section_tabs};
use super::http_support::cookie_panel;

const CHECK: f32 = 28.0;
const KIND: f32 = 72.0;
const END: f32 = 28.0;

fn msg(message: EnvMsg) -> Msg {
    Msg::Http(HttpMsg::Env(message))
}

fn environments(state: &HttpState) -> Vec<(String, String)> {
    state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace["environments"].as_array())
        .into_iter()
        .flatten()
        .map(|item| {
            (
                item["id"].as_str().unwrap_or("").to_owned(),
                item["name"].as_str().unwrap_or("Environment").to_owned(),
            )
        })
        .collect()
}

fn active(state: &HttpState) -> Option<&str> {
    state.workspace.as_ref()?["activeEnvironmentId"].as_str()
}

/// The page's own side column, with the section tabs on top.
pub(super) fn environment_side<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.http;
    let node = |id: Option<String>, name: String, note: &'static str| -> Element<'a, Msg> {
        let selected = state.env_edit == id;
        let content = row![
            http_kit::elided(look, Role::Body, Ink::Text, None, name),
            ui::line(look, Role::Caption, Ink::Text3, note),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        http_kit::tree_row(
            look,
            content,
            selected,
            ui::tokens::SP2,
            msg(EnvMsg::Select(id)),
        )
    };
    let mut list = column![node(None, "Globals".to_owned(), "")].spacing(ui::tokens::SP_H);
    list = list.push(
        container(ui::line(look, Role::Caption, Ink::Text3, "Environments")).padding(Padding {
            top: ui::tokens::SP2,
            left: ui::tokens::SP2,
            ..Padding::ZERO
        }),
    );
    for (id, name) in environments(state) {
        let note = if active(state) == Some(id.as_str()) {
            "active"
        } else {
            ""
        };
        list = list.push(node(Some(id), name, note));
    }
    let head = row![
        ui::line(look, Role::Label, Ink::Text, "Environments"),
        Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::PLUS,
            "New environment",
            ui::IconSize::Sm,
            false,
            state.workspace.is_some().then(|| msg(EnvMsg::New)),
        ),
        import_menu(state, look),
    ]
    .align_y(Vertical::Center);
    let content = column![
        section_tabs(state, look),
        container(head).padding(Padding {
            top: ui::tokens::SP2,
            right: ui::tokens::SP2,
            bottom: ui::tokens::SP1,
            left: ui::tokens::SP3,
        }),
        ui::scroll(
            look,
            container(list).padding(Padding::from([0.0, ui::tokens::SP2]))
        ),
        container(ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            "Ctrl+E switches the active one"
        ))
        .padding(ui::tokens::SP3),
    ];
    http_kit::fill(look.p.chrome, 0.0, content)
        .width(Length::Fixed(ui::tokens::SIDEBAR))
        .height(Length::Fill)
        .into()
}

/// The open variable set: its name, what can be done with it, and its rows.
pub(super) fn environment_page<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    if state.workspace.is_none() {
        return ui::page_fixed(ui::loading(look, "Loading HTTP workspace…"));
    }
    if let Some(shown) = &state.matrix {
        return matrix::matrix_page(state, shown, look);
    }
    let open = state
        .env_edit
        .as_deref()
        .and_then(|id| environments(state).into_iter().find(|item| item.0 == id));
    let title: Element<'a, Msg> = match &open {
        Some((_, name)) => container(http_field::title(look, "Environment name", name, |value| {
            msg(EnvMsg::Rename(value))
        }))
        .width(Length::Fill)
        .into(),
        None => container(ui::line(look, Role::SectionTitle, Ink::Text, "Globals"))
            .width(Length::Fill)
            .into(),
    };
    let mut head = row![title]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    head = head.push(http_buttons::quiet(
        look,
        None,
        "Matrix",
        None,
        false,
        Msg::Http(HttpMsg::Matrix(MatrixMsg::Open(true))),
    ));
    head = head.push(http_buttons::quiet(
        look,
        Some(ui::icons::EYE),
        if state.env_reveal {
            "Hide secrets"
        } else {
            "Show secrets"
        },
        None,
        state.env_reveal,
        msg(EnvMsg::Reveal),
    ));
    if let Some((id, _)) = &open {
        let is_active = active(state) == Some(id.as_str());
        let make = ui::btn(
            look,
            Kind::Default,
            if is_active { "Active" } else { "Make active" },
        )
        .size(Size::Sm);
        head = head.push(if is_active {
            make
        } else {
            make.on_press(Msg::Http(HttpMsg::SetEnvironment(Some(id.clone()))))
        });
        head = head.push(
            ui::btn(look, Kind::DangerQuiet, "Delete…")
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::AskDeleteEnvironment(id.clone()))),
        );
    }
    let note = if open.is_some() {
        "Shared values are saved with the workspace; current values stay on this computer."
    } else {
        "Globals are available in every environment."
    };
    let mut page = column![
        head,
        ui::tc(look, Role::Secondary, Ink::Text3, note),
        table(state, look),
        ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "Variables resolve in this order: set by a script, data file (runner), environment, \
             collection, globals. Agents can read names and shared values, and use secrets only \
             by sending a request through Dawsha."
        ),
    ]
    .spacing(ui::tokens::SP3);
    if open.is_none() {
        page = page.push(cookie_panel(state, look));
    }
    ui::scroll_sized(
        look,
        container(page).padding([ui::tokens::SP4, ui::tokens::SP5]),
        Length::Fill,
        Length::Fill,
    )
}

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

fn table<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let head = |label: &'static str| -> Element<'a, Msg> {
        container(ui::line(look, Role::Caption, Ink::Text3, label))
            .padding(Padding::from([0.0, ui::tokens::SP1]))
            .into()
    };
    let mut body = column![http_kit::ruled(
        look,
        container(columns([
            Space::new().into(),
            head("Variable"),
            head("Type"),
            head("Shared value"),
            head("Current value"),
            Space::new().into(),
        ]))
        .height(Length::Fixed(24.0))
        .align_y(Vertical::Center),
    )];
    let rows = variables(state).map(Vec::as_slice).unwrap_or_default();
    for (index, value) in rows.iter().enumerate() {
        body = body.push(line(state, look, index, Some(value)));
    }
    body = body.push(line(state, look, rows.len(), None));
    body.into()
}

fn line<'a>(
    state: &'a HttpState,
    look: &Look,
    index: usize,
    value: Option<&Value>,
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
        container(ui::line(look, Role::Secondary, Ink::Text3, "not shared"))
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
    http_kit::ruled(
        look,
        container(columns([
            check,
            cell(if blank { "Name" } else { "" }, "key", false),
            kind,
            shared,
            cell("", "currentValue", secret && !state.env_reveal),
            end,
        ]))
        .height(Length::Fixed(30.0))
        .align_y(Vertical::Center),
    )
}
