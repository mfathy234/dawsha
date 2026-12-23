//! The mock servers page: each saved server with its routes, the chosen route's reply and the calls it served.

use super::http_response::{scroll, status_hue};
use crate::app::http::mocks::{MockMsg, Panel};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, text::Wrapping, Space};
use iced::{Alignment, Element, Length, Padding};

#[path = "http_mock_calls.rs"]
mod served;
use served::calls;

const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];
const STATUSES: [u64; 11] = [200, 201, 204, 400, 401, 403, 404, 409, 422, 500, 503];
const ROUTES_WIDTH: f32 = 196.0;

fn send(message: MockMsg) -> Msg {
    Msg::Http(HttpMsg::Mock(message))
}

fn pad() -> Padding {
    Padding::from([ui::tokens::SP2, ui::tokens::SP4])
}

fn muted<'a>(look: &Look, words: impl Into<String>) -> Element<'a, Msg> {
    ui::line(look, Role::Secondary, Ink::Text3, words.into()).into()
}

fn head<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let collections = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace["collections"].as_array());
    let add = ui::btn(look, Kind::Primary, "New mock server")
        .icon(ui::icons::PLUS)
        .on_press(send(MockMsg::Menu(!state.mocks.menu)));
    let popup = state.mocks.menu.then(|| {
        let mut items: Vec<Element<'a, Msg>> = collections
            .into_iter()
            .flatten()
            .filter_map(|collection| {
                Some(ui::menu_item(
                    look,
                    ui::Lead::None,
                    collection["name"].as_str()?,
                    None,
                    false,
                    Some(send(MockMsg::New(collection["id"].as_str()?.to_owned()))),
                ))
            })
            .collect();
        if items.is_empty() {
            items.push(muted(look, "Make a collection first."));
        }
        ui::menu(look, 240.0, items)
    });
    let line = row![
        ui::line(look, Role::SectionTitle, Ink::Text, "Mock servers"),
        container(http_kit::elided(
            look,
            Role::Secondary,
            Ink::Text3,
            None,
            "serve saved examples on a local port"
        ))
        .width(Length::Fill)
        .clip(true),
        ui::hung_menu(add, popup, send(MockMsg::Menu(false))),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    column![container(line).padding(pad()), ui::card::seam(look)].into()
}

fn title<'a>(look: &Look, panel: &'a Panel) -> Element<'a, Msg> {
    let routes = panel.routes.len();
    let status = panel.live.map_or_else(
        || "stopped".to_owned(),
        |port| format!("http://localhost:{port} · serving {routes} routes from {routes} examples"),
    );
    let id = panel.id.clone();
    let act = |kind: Kind, words: &'static str, message: MockMsg| {
        ui::btn(look, kind, words)
            .size(Size::Sm)
            .on_press(send(message))
    };
    row![
        ui::switch::switch(look, panel.live.is_some(), move |_| send(MockMsg::Toggle(
            id.clone()
        ))),
        container(column![
            http_kit::elided(look, Role::Body, Ink::Text, None, panel.name.clone()),
            http_kit::elided(look, Role::MonoSm, Ink::Text3, None, status),
        ])
        .width(Length::Fill)
        .clip(true),
        act(Kind::Ghost, "Copy URL", MockMsg::CopyUrl(panel.id.clone())),
        act(
            Kind::Ghost,
            "Use as environment",
            MockMsg::UseAsEnvironment(panel.id.clone())
        ),
        act(Kind::Ghost, "Delete…", MockMsg::AskDelete(panel.id.clone())),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn settings<'a>(look: &Look, panel: &'a Panel) -> Element<'a, Msg> {
    let port_id = panel.id.clone();
    let delay_id = panel.id.clone();
    let mut port = ui::field(look, "Port", panel.port.clone())
        .mono()
        .compact()
        .width(Length::Fixed(80.0));
    if panel.live.is_none() {
        port = port.on_input(move |text| send(MockMsg::Port(port_id.clone(), text)));
    }
    let delay = ui::field(look, "0", panel.delay.clone())
        .mono()
        .compact()
        .width(Length::Fixed(80.0))
        .on_input(move |text| send(MockMsg::Delay(delay_id.clone(), text)));
    row![
        muted(look, "Port"),
        port,
        muted(look, "Latency"),
        delay,
        muted(look, "ms"),
        Space::new().width(ui::tokens::SP3),
        muted(look, "Unmatched: 404 with a hint"),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn routes<'a>(look: &Look, panel: &'a Panel) -> Element<'a, Msg> {
    let chosen = panel.route();
    let mut list = column![ui::line(look, Role::Caption, Ink::Text3, "Routes")].spacing(2);
    for route in &panel.routes {
        list = list.push(ui::press_row(
            look,
            row![
                container(http_kit::method_word(look, &route.method)).width(Length::Fixed(52.0)),
                ui::tc(look, Role::MonoSm, Ink::Text, route.path.clone())
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .spacing(ui::tokens::SP1),
            chosen == Some(route),
            send(MockMsg::Select(
                panel.id.clone(),
                route.request.clone(),
                route.example.clone(),
            )),
        ));
    }
    let mut add = ui::btn(look, Kind::Ghost, "Add route").size(Size::Sm);
    if !panel.collection.is_empty() {
        add = add.on_press(send(MockMsg::AddRoute(panel.id.clone())));
    }
    list.push(add).width(Length::Fixed(ROUTES_WIDTH)).into()
}

fn picker<'a>(
    look: &Look,
    label: String,
    open: bool,
    toggle: Msg,
    close: Msg,
    items: Vec<(String, bool, Msg)>,
) -> Element<'a, Msg> {
    let anchor = http_buttons::drop_button(look, None, label, Length::Shrink, toggle);
    let popup = open.then(|| {
        let rows = items
            .into_iter()
            .map(|(words, checked, message)| {
                ui::menu_item(look, ui::Lead::None, words, None, checked, Some(message))
            })
            .collect();
        ui::menu(look, 140.0, rows)
    });
    ui::hung_menu(anchor, popup, close)
}

fn editor<'a>(state: &'a HttpState, look: &Look, panel: &'a Panel) -> Element<'a, Msg> {
    let Some(route) = panel.route() else {
        return ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "This collection has no routes yet. Add one, or use \"Save as example\" on a response.",
        )
        .into();
    };
    let id = &panel.id;
    let open = |status: bool| state.mocks.list.as_ref() == Some(&(id.clone(), status));
    let toggle = |status: bool| send(MockMsg::List((!open(status)).then(|| (id.clone(), status))));
    let method = picker(
        look,
        route.method.clone(),
        open(false),
        toggle(false),
        send(MockMsg::List(None)),
        METHODS
            .into_iter()
            .map(|method| {
                (
                    method.to_owned(),
                    method == route.method,
                    send(MockMsg::Method(id.clone(), method)),
                )
            })
            .collect(),
    );
    let status = picker(
        look,
        format!("Status {}", route.status),
        open(true),
        toggle(true),
        send(MockMsg::List(None)),
        STATUSES
            .into_iter()
            .map(|code| {
                (
                    format!("Status {code}"),
                    code == route.status,
                    send(MockMsg::Status(id.clone(), code)),
                )
            })
            .collect(),
    );
    let path_id = id.clone();
    let path = ui::field(look, "/api/path", panel.path.clone())
        .mono()
        .compact()
        .on_input(move |text| send(MockMsg::Path(path_id.clone(), text)))
        .on_submit(send(MockMsg::SavePath(id.clone())));
    let mut path_line = row![method, path].spacing(ui::tokens::SP2);
    if panel.path != route.path {
        path_line = path_line.push(
            ui::btn(look, Kind::Default, "Save path")
                .size(Size::Sm)
                .on_press(send(MockMsg::SavePath(id.clone()))),
        );
    }
    let body_id = id.clone();
    let mut test = ui::btn(look, Kind::Default, "Send test request").size(Size::Sm);
    if panel.live.is_some() {
        test = test.on_press(send(MockMsg::SendTest(id.clone())));
    }
    let mut actions = row![
        ui::line(look, Role::Label, Ink::Text, "JSON response"),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Remove route…")
            .size(Size::Sm)
            .on_press(send(MockMsg::AskRemoveRoute(id.clone()))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if panel.body_changed() {
        actions = actions.push(
            ui::btn(look, Kind::Default, "Save response")
                .size(Size::Sm)
                .on_press(send(MockMsg::SaveBody(id.clone()))),
        );
    }
    let mut editor = column![
        path_line.push(status).align_y(Alignment::Center),
        actions.push(test),
        ui::tile(
            look,
            ui::Tile::Well,
            ui::http_field::area(
                look,
                "Response body",
                &panel.body,
                move |action| send(MockMsg::Body(body_id.clone(), action)),
                Length::Fixed(132.0),
            ),
        )
        .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2);
    match &panel.reply {
        Some(Ok((status, ms, body))) => {
            editor = editor
                .push(http_kit::hued(
                    look,
                    status_hue(*status),
                    format!("{status} in {ms} ms"),
                ))
                .push(
                    ui::tc(look, Role::MonoSm, Ink::Text2, body.clone())
                        .wrapping(Wrapping::WordOrGlyph),
                );
        }
        Some(Err(error)) => {
            editor = editor.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
        }
        None => {}
    }
    editor.width(Length::Fill).into()
}

pub(super) fn mocks_page<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let mut list = column![];
    for panel in &state.mocks.panels {
        list = list
            .push(
                column![
                    title(look, panel),
                    settings(look, panel),
                    row![routes(look, panel), editor(state, look, panel)].spacing(ui::tokens::SP4),
                    calls(look, panel),
                ]
                .spacing(ui::tokens::SP3)
                .padding(pad()),
            )
            .push(ui::card::seam(look));
    }
    let body: Element<'a, Msg> = if state.mocks.panels.is_empty() {
        ui::empty(
            look,
            "No mock servers",
            "A mock server answers with the examples saved in a collection, so you can build against an API that does not exist yet.",
            Vec::new(),
        )
    } else {
        scroll(look, list)
    };
    column![head(state, look), body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
