//! The Side panel's HTTP tab: a quick request line, this session's waiting requests and the calls it made.

use crate::app::http::agents::Pending;
use crate::app::http::quick::{self, QuickMsg, METHODS};
use crate::app::http::{session, HttpMsg};
use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use dawsha_core::ids::SessionId;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length};
use serde_json::Value;

/// The newest calls listed.
const SHOWN: usize = 100;
const RESPONSE_HEIGHT: f32 = 160.0;
/// More of a body than this is read on the HTTP screen.
const BODY_SHOWN: usize = 4_000;
/// The window's height the panel needs around a preview; the preview never scrolls, the native page would not follow.
const PREVIEW_CHROME: f32 = 260.0;

#[path = "http_detail.rs"]
mod editor;
use editor::detail;

fn send(message: QuickMsg) -> Msg {
    Msg::Http(HttpMsg::Quick(message))
}

/// Requests of this session's agent that wait for Allow or Deny.
pub(super) fn waiting(app: &App, session: SessionId) -> usize {
    mine(app, session).len()
}

fn mine(app: &App, session: SessionId) -> Vec<Pending> {
    let id = session.0.to_string();
    app.http_agents
        .hub
        .waiting()
        .into_iter()
        .filter(|pending| pending.approval.pane_id == id)
        .collect()
}

fn environment<'a>(app: &'a App, workspace: Option<&'a Value>, look: &Look) -> Element<'a, Msg> {
    let all = workspace
        .and_then(|w| w["environments"].as_array())
        .map_or(&[][..], Vec::as_slice);
    let active = workspace.and_then(|w| w["activeEnvironmentId"].as_str());
    let name = all
        .iter()
        .find(|e| e["id"].as_str() == active)
        .and_then(|e| e["name"].as_str())
        .unwrap_or("No environment");
    let popup = app.http.quick.env_open.then(|| {
        let mut items: Vec<Element<'a, Msg>> = all
            .iter()
            .filter_map(|e| {
                let id = e["id"].as_str()?;
                Some(ui::menu_item(
                    look,
                    ui::Lead::None,
                    e["name"].as_str().unwrap_or("Environment"),
                    None,
                    active == Some(id),
                    Some(send(QuickMsg::Environment(Some(id.to_owned())))),
                ))
            })
            .collect();
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            "No environment",
            None,
            active.is_none(),
            Some(send(QuickMsg::Environment(None))),
        ));
        ui::menu(look, 220.0, items)
    });
    ui::hung_menu(
        ui::http_buttons::drop_button(
            look,
            Some(icons::ENV),
            ui::fit_text(name, 11),
            Length::Shrink,
            send(QuickMsg::EnvMenu(!app.http.quick.env_open)),
        ),
        popup,
        send(QuickMsg::EnvMenu(false)),
    )
}

fn line<'a>(app: &'a App, pane: &Pane, look: &Look) -> Element<'a, Msg> {
    let state = &app.http.quick;
    let folder = session::folder_of(app, pane.snapshot.session);
    let workspace = session::workspace(&app.http, &folder);
    let popup = state.method_open.then(|| {
        let items = METHODS
            .into_iter()
            .map(|method| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    method,
                    None,
                    method == state.method(),
                    Some(send(QuickMsg::Method(method))),
                )
            })
            .collect();
        ui::menu(look, 130.0, items)
    });
    let method = ui::hung_menu(
        ui::http_buttons::drop_button(
            look,
            None,
            state.method(),
            Length::Shrink,
            send(QuickMsg::MethodMenu(!state.method_open)),
        ),
        popup,
        send(QuickMsg::MethodMenu(false)),
    );
    let ready = !state.text.trim().is_empty() && !state.sending() && workspace.is_some();
    let go = send(QuickMsg::Send(pane.snapshot.session));
    let mut field = ui::field(look, "URL, curl, or a saved request", state.text.clone())
        .mono()
        .compact()
        .on_input(|text| send(QuickMsg::Text(text)))
        .on_paste(|text| send(QuickMsg::Pasted(text)));
    if ready {
        field = field.on_submit(go.clone());
    }
    let detail = detail(app, look);
    let mut body = column![row![
        method,
        field,
        ui::btn(look, Kind::Primary, "Send")
            .size(Size::Sm)
            .on_press_maybe(ready.then_some(go)),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Alignment::Center),]
    .spacing(ui::tokens::SP2);
    body = body.push(detail);
    let suggested = quick::suggestions(&app.http, workspace);
    if !suggested.is_empty() {
        body = body.push(
            Column::with_children(suggested.into_iter().map(|name| {
                ui::btn(look, Kind::Ghost, ui::fit_text(&name, 34))
                    .size(Size::Sm)
                    .on_press(send(QuickMsg::Text(name)))
                    .into()
            }))
            .spacing(2),
        );
    }
    let hint: Element<'a, Msg> = if state.sending() {
        row![
            ui::line(look, Role::Secondary, Ink::Text, "Sending…")
                .color(ui::http_kit::hue(look, ui::http_kit::Hue::Blue)),
            ui::line(
                look,
                Role::MonoSm,
                Ink::Text2,
                format!(
                    "{:.1} s",
                    state.started.map_or(0.0, |at| at.elapsed().as_secs_f64())
                )
            ),
            Space::new().width(Length::Fill),
            ui::btn(look, Kind::Ghost, "Cancel")
                .size(Size::Sm)
                .on_press(send(QuickMsg::Cancel)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .into()
    } else {
        let (words, ink) = match (session::error(&app.http, &folder), state.hint.as_str()) {
            (_, hint) if !hint.is_empty() => (
                hint.to_owned(),
                if state.failed {
                    Ink::Danger
                } else {
                    Ink::Text3
                },
            ),
            (Some(error), _) => (error.to_owned(), Ink::Danger),
            _ if workspace.is_none() => ("Loading…".to_owned(), Ink::Text3),
            _ => (
                "Paste a curl here, or type the name of a saved request.".to_owned(),
                Ink::Text3,
            ),
        };
        ui::tc(look, Role::Caption, ink, words)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into()
    };
    body.push(hint).into()
}

fn response<'a>(look: &Look, entry: &Value) -> Element<'a, Msg> {
    let response = &entry["response"];
    let words = if let Some(error) = response["error"].as_str() {
        error.to_owned()
    } else {
        match response["bodyText"].as_str() {
            Some("") => "The response had no body.".to_owned(),
            Some(body) => body.chars().take(BODY_SHOWN).collect(),
            None if response.is_null() => "No response was kept for this call.".to_owned(),
            None => "The body was not kept.".to_owned(),
        }
    };
    let text = ui::tc(look, Role::MonoSm, Ink::Text2, words)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill);
    ui::tile(
        look,
        ui::Tile::Well,
        ui::scroll_fit(look, text, RESPONSE_HEIGHT),
    )
    .width(Length::Fill)
    .into()
}

fn call<'a>(app: &'a App, look: &Look, entry: &Value) -> Element<'a, Msg> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let id = text(&entry["id"]);
    let open = app.http.quick.open.contains(&id);
    let status = entry["status"].as_u64();
    let ink = match status {
        Some(code) if code < 400 => Ink::Done,
        _ => Ink::Danger,
    };
    let who = if entry["caller"]["kind"] == "agent" {
        text(&entry["caller"]["title"])
    } else {
        "You".to_owned()
    };
    let at = entry["at"]
        .as_i64()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    let took = entry["totalMs"]
        .as_f64()
        .map_or_else(String::new, |ms| format!("{ms:.0} ms"));
    let top = column![
        row![
            ui::method_chip::<Msg>(look, text(&entry["method"])),
            container(ui::fit_line(
                look,
                Role::MonoSm,
                Ink::Text,
                text(&entry["url"])
            ))
            .width(Length::Fill)
            .clip(true),
            ui::line(
                look,
                Role::Caption,
                ink,
                status.map_or_else(|| "err".to_owned(), |code| code.to_string())
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
        row![
            container(ui::fit_line(
                look,
                Role::Caption,
                Ink::Text3,
                format!("{who} · {at}")
            ))
            .width(Length::Fill)
            .clip(true),
            ui::line(look, Role::Caption, Ink::Text3, took),
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(2);
    let summary = ui::press_row(look, top, open, send(QuickMsg::Call(id.clone())));
    let mut card = column![summary].spacing(ui::tokens::SP2);
    if open {
        card = card
            .push(
                ui::tc(look, Role::MonoSm, Ink::Text3, text(&entry["url"]))
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            )
            .push(response(look, entry));
        let preview = quick::previewable(&entry["response"]).then(|| {
            ui::btn(look, Kind::Ghost, "Preview")
                .size(Size::Sm)
                .on_press(send(QuickMsg::Preview(Some(id.clone()))))
        });
        let open = ui::btn(look, Kind::Ghost, "Open in HTTP")
            .size(Size::Sm)
            .on_press(send(QuickMsg::OpenCall(id)));
        card = card.push(
            row![open]
                .push(preview)
                .push(Space::new().width(Length::Fill)),
        );
    }
    card.into()
}

fn preview<'a>(app: &App, look: &Look, entry: &Value) -> Element<'a, Msg> {
    let url = entry["url"].as_str().unwrap_or_default().to_owned();
    let bar = row![
        container(ui::fit_line(look, Role::MonoSm, Ink::Text, url))
            .width(Length::Fill)
            .clip(true),
        ui::btn(look, Kind::Ghost, "Close preview")
            .size(Size::Sm)
            .on_press(send(QuickMsg::Preview(None))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let height = (app.window.height - PREVIEW_CHROME).max(RESPONSE_HEIGHT);
    let page = container(crate::view::html_view::stage(
        crate::view::html_view::Place::Side,
    ))
    .height(Length::Fixed(height))
    .width(Length::Fill);
    column![bar, page].spacing(ui::tokens::SP2).into()
}

pub(super) fn calls<'a>(app: &'a App, pane: &Pane, look: &Look) -> Element<'a, Msg> {
    let session = pane.snapshot.session;
    let id = session.0.to_string();
    if let Some(entry) = quick::previewed(app, session) {
        return preview(app, look, entry);
    }
    let folder = session::folder_of(app, session);
    let open = ui::btn(look, Kind::Ghost, "Open in HTTP")
        .size(Size::Sm)
        .on_press(send(QuickMsg::OpenProject(folder.clone())));
    let head = row![
        environment(app, session::workspace(&app.http, &folder), look),
        Space::new().width(Length::Fill),
        open
    ]
    .align_y(Alignment::Center);
    let mut list = column![head, line(app, pane, look)].spacing(ui::tokens::SP3);
    let front = app.http_agents.hub.front().map(|(pending, _)| pending.id);
    for pending in mine(app, session) {
        let first = front == Some(pending.id);
        let more = if first {
            String::new()
        } else {
            "Waits its turn".to_owned()
        };
        let id = pending.id;
        let question = crate::view::http_approval::question(app, look, pending, more, first, true);
        let card = container(question).padding(ui::tokens::SP2).into();
        let card = if first {
            crate::view::http_approval::keyed(app, look, id, card, ui::tokens::R_CONTROL)
        } else {
            card
        };
        list = list.push(ui::card::seam(look)).push(card);
    }
    let mut calls = session::calls(&app.http, &id);
    calls.truncate(SHOWN);
    list = list.push(ui::card::seam(look));
    if calls.is_empty() {
        list = list.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Calls this session makes, by you or the agent, show up here.",
        ));
    }
    for entry in calls {
        list = list.push(call(app, look, entry));
    }
    list.into()
}
