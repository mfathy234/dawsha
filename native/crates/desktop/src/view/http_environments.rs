//! The Environments page: the list of variable sets and the table of the open one.

#[path = "http_matrix.rs"]
mod matrix;
#[path = "http_environments_table.rs"]
mod variables_table;

use crate::app::http::env_page::EnvMsg;
use crate::app::http::matrix::MatrixMsg;
use crate::app::http::{HttpMsg, HttpState};
use crate::app::{App, Msg};
use crate::ui::http_field;
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};

use super::http_side::{column_width, import_menu, section_tabs};
use super::http_support::cookie_panel;
use variables_table::table;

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
        ui::line(look, Role::Head, Ink::Text, "Environments"),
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
        section_tabs(state, look, column_width(app)),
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
            crate::shortcuts::shown("Ctrl+E switches the active one")
        ))
        .padding(ui::tokens::SP3),
    ];
    http_kit::fill(look.p.chrome, 0.0, content)
        .width(Length::Fixed(column_width(app)))
        .height(Length::Fill)
        .into()
}

/// Below this width the actions go under the set's name.
const STACK_HEAD_BELOW: f32 = 420.0;
/// Below this width a variable takes two lines: names and values stay readable.
const NARROW_TABLE: f32 = 460.0;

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
    let named = open.clone();
    let head_look = *look;
    let head = responsive(move |size| head_at(state, &head_look, named.clone(), size.width))
        .height(Length::Shrink);
    let note = if open.is_some() {
        "Shared values are saved with the workspace; current values stay on this computer."
    } else {
        "Globals are available in every environment."
    };
    let mut page = column![
        head,
        ui::tc(look, Role::Secondary, Ink::Text3, note),
        responsive(move |size| table(state, &head_look, size.width < NARROW_TABLE))
            .height(Length::Shrink),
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

/// The set's name and its actions: one line, or the actions under the name when narrow.
fn head_at<'a>(
    state: &'a HttpState,
    look: &Look,
    open: Option<(String, String)>,
    width: f32,
) -> Element<'a, Msg> {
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
    let stacked = width < STACK_HEAD_BELOW;
    let mut head = row![].spacing(ui::tokens::SP2).align_y(Vertical::Center);
    let mut above = None;
    if stacked {
        above = Some(title);
    } else {
        head = head.push(title);
    }
    head = head.push(http_buttons::quiet(
        look,
        None,
        "Matrix",
        None,
        false,
        Msg::Http(HttpMsg::Matrix(MatrixMsg::Open(true))),
    ));
    let reveal = if state.env_reveal {
        "Hide secrets"
    } else {
        "Show secrets"
    };
    head = head.push(if stacked {
        ui::icon_btn(
            look,
            ui::icons::EYE,
            reveal,
            ui::IconSize::Md,
            state.env_reveal,
            Some(msg(EnvMsg::Reveal)),
        )
    } else {
        http_buttons::quiet(
            look,
            Some(ui::icons::EYE),
            reveal,
            None,
            state.env_reveal,
            msg(EnvMsg::Reveal),
        )
    });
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
        let delete = Msg::Http(HttpMsg::AskDeleteEnvironment(id.clone()));
        head = head.push(if stacked {
            ui::icon_btn(
                look,
                ui::icons::TRASH,
                "Delete environment…",
                ui::IconSize::Md,
                false,
                Some(delete),
            )
        } else {
            ui::btn(look, Kind::DangerQuiet, "Delete…")
                .size(Size::Sm)
                .on_press(delete)
                .into()
        });
    }
    match above {
        Some(title) => column![title, head.wrap()].spacing(ui::tokens::SP2).into(),
        None => head.into(),
    }
}
