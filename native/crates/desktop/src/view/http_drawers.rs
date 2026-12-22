//! The status bar, the console below the request and the code snippet drawer.

use crate::app::http::{HttpMenu, HttpMsg, HttpPage, HttpState};
use crate::app::{App, Msg};
use crate::ui::{self, http_buttons, http_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

const SHORTCUTS: [(&str, &str); 8] = [
    ("Send", "Ctrl Enter"),
    ("Save", "Ctrl S"),
    ("New request tab", "Ctrl T"),
    ("Close tab", "Ctrl W"),
    ("Switch environment", "Ctrl E"),
    ("Cancel a request", "Esc"),
    ("Console", "Ctrl Alt C"),
    ("Code snippet", "Ctrl Alt K"),
];

fn status_message<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let message: Element<'a, Msg> = if let Some(error) = &state.error {
        ui::line(look, Role::Secondary, Ink::Danger, error.clone()).into()
    } else if let Some(notice) = &state.notice {
        ui::line(look, Role::Secondary, Ink::Accent, notice.clone()).into()
    } else {
        Space::new().into()
    };
    container(message).width(Length::Fill).clip(true).into()
}

fn shortcuts_menu<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let shortcuts_open = state.menu == Some(HttpMenu::Shortcuts);
    let popup = shortcuts_open.then(|| {
        let items = SHORTCUTS
            .iter()
            .map(|(name, key)| {
                container(row![
                    ui::line(look, Role::Secondary, Ink::Text, *name),
                    Space::new().width(Length::Fill),
                    ui::line(look, Role::MonoSm, Ink::Text3, *key),
                ])
                .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]))
                .into()
            })
            .collect();
        ui::menu(look, 290.0, items)
    });
    ui::hung_menu(
        http_buttons::quiet(
            look,
            None,
            "Shortcuts",
            None,
            shortcuts_open,
            Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Shortcuts))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    )
}

/// The one line bar under the work area.
pub(super) fn status_bar<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.http;
    let mock = state.mock_server.as_ref().map_or_else(
        || "Mock: off".to_owned(),
        |server| format!("localhost:{}", server.port),
    );
    let look_copy = *look;
    let summary = super::http_side::workspace_summary(app);
    let console_open = state.console_open;
    // Narrow work areas drop the summary first, then the key list, as the released app does.
    let bar = responsive(move |size| {
        let look = &look_copy;
        let mut bar = row![
            http_buttons::quiet(
                look,
                Some(ui::icons::TERMINAL),
                "Console",
                None,
                console_open,
                Msg::Http(HttpMsg::ToggleConsole),
            ),
            http_buttons::quiet(
                look,
                Some(ui::icons::PLAY),
                "Runner",
                None,
                false,
                Msg::Http(HttpMsg::Navigate(HttpPage::Runner)),
            ),
            http_buttons::quiet(
                look,
                Some(ui::icons::SERVER),
                mock.clone(),
                None,
                false,
                Msg::Http(HttpMsg::Navigate(HttpPage::Mocks)),
            ),
            status_message(state, look),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        if size.width >= 620.0 {
            bar = bar.push(ui::line(look, Role::Caption, Ink::Text3, summary.clone()));
        }
        if size.width >= 420.0 {
            bar = bar.push(shortcuts_menu(state, look));
        }
        container(bar)
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .into()
    });
    column![
        ui::card::seam(look),
        http_kit::fill(look.p.chrome, 0.0, bar)
            .height(Length::Fixed(28.0))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .width(Length::Fill)
    ]
    .into()
}

fn drawer_head<'a>(
    look: &Look,
    title: &'static str,
    note: &'static str,
    close: HttpMsg,
) -> Element<'a, Msg> {
    container(
        row![
            ui::line(look, Role::Label, Ink::Text, title),
            container(ui::line(look, Role::Caption, Ink::Text3, note))
                .width(Length::Fill)
                .clip(true),
            ui::icon_btn(
                look,
                ui::icons::CLOSE_SMALL,
                "Close",
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(close)),
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center),
    )
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]))
    .into()
}

/// The console under the work area: every request sent, with its script logs.
pub(super) fn console<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let mut lines = column![]
        .spacing(ui::tokens::SP_H)
        .padding(Padding::from([0.0, ui::tokens::SP3]));
    let line = |text: String| ui::line(look, Role::MonoSm, Ink::Text2, text);
    for entry in state.history.iter().take(100).rev() {
        let status = entry["status"]
            .as_u64()
            .map_or_else(|| "failed".to_owned(), |status| status.to_string());
        let time = entry["totalMs"]
            .as_f64()
            .map_or_else(String::new, super::http_response::format_ms);
        lines = lines.push(line(format!(
            "{} {}  {status}  {time}",
            entry["method"].as_str().unwrap_or("GET"),
            entry["url"].as_str().unwrap_or("")
        )));
    }
    let logs = state
        .response
        .as_ref()
        .and_then(|response| response["logs"].as_array());
    for entry in logs.into_iter().flatten() {
        lines = lines.push(line(
            entry
                .as_str()
                .map_or_else(|| entry.to_string(), str::to_owned),
        ));
    }
    if state.history.is_empty() && logs.is_none_or(Vec::is_empty) {
        lines = lines.push(line("Nothing yet. Send a request.".to_owned()));
    }
    let content = column![
        drawer_head(
            look,
            "Console",
            "every request, with script logs",
            HttpMsg::ToggleConsole
        ),
        ui::scroll(look, lines)
    ];
    column![
        ui::card::seam(look),
        http_kit::fill(look.p.chrome, 0.0, content)
            .width(Length::Fill)
            .height(Length::Fixed(190.0))
    ]
    .into()
}

const LANGUAGES: [(&str, &str); 5] = [
    ("curl", "cURL"),
    ("fetch", "JavaScript"),
    ("csharp", "C#"),
    ("python", "Python"),
    ("http", "Raw HTTP"),
];

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn snippet(state: &HttpState) -> String {
    let method = if state.request_kind == "websocket" {
        "GET"
    } else {
        state.request_method.as_str()
    };
    let url = &full_url(state);
    match state.code_language.as_str() {
        "fetch" => format!("fetch({url:?}, {{\n  method: {method:?}\n}});"),
        "csharp" => {
            format!("using var request = new HttpRequestMessage(HttpMethod.{method}, {url:?});")
        }
        "python" => format!("import requests\n\nresponse = requests.request({method:?}, {url:?})"),
        "http" => format!("{method} {url} HTTP/1.1"),
        _ => format!("curl --request {method} --url {}", shell_quote(url)),
    }
}

/// The address with its switched-on query parameters, as it is sent.
fn full_url(state: &HttpState) -> String {
    let request = serde_json::from_str::<Value>(&state.editor.text()).unwrap_or(Value::Null);
    let query: Vec<String> = request["params"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["enabled"].as_bool() != Some(false))
        .filter_map(|row| {
            let key = row["key"].as_str().filter(|key| !key.is_empty())?;
            Some(format!("{key}={}", row["value"].as_str().unwrap_or("")))
        })
        .collect();
    if query.is_empty() {
        state.request_url.clone()
    } else {
        format!("{}?{}", state.request_url, query.join("&"))
    }
}

/// The code snippet drawer at the right side.
pub(super) fn code_drawer<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let current = LANGUAGES
        .iter()
        .find(|item| item.0 == state.code_language)
        .unwrap_or(&LANGUAGES[0]);
    let popup = (state.menu == Some(HttpMenu::CodeLanguage)).then(|| {
        let items = LANGUAGES
            .iter()
            .map(|(id, label)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    *label,
                    None,
                    *id == current.0,
                    Some(Msg::Http(HttpMsg::SetCodeLanguage((*id).to_owned()))),
                )
            })
            .collect();
        ui::menu(look, 220.0, items)
    });
    let code = snippet(state);
    let picker = ui::hung_menu(
        http_buttons::drop_button(
            look,
            None,
            current.1,
            Length::Fill,
            Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::CodeLanguage))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    );
    let tools = container(
        row![
            picker,
            http_buttons::quiet(
                look,
                Some(ui::icons::COPY),
                "Copy",
                None,
                false,
                Msg::Http(HttpMsg::CopyCode(code.clone()))
            )
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center),
    )
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]));
    let well = http_kit::fill(
        look.p.well,
        ui::tokens::R_TILE,
        ui::scroll(
            look,
            container(
                ui::tc(look, Role::MonoSm, Ink::Text2, code)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .padding(ui::tokens::SP3),
        ),
    )
    .width(Length::Fill)
    .height(Length::Fill);
    let content = column![
        drawer_head(look, "Code snippet", "", HttpMsg::ToggleCode),
        tools,
        container(well).padding(ui::tokens::SP3)
    ];
    row![
        ui::card::seam_v(look),
        http_kit::fill(look.p.chrome, 0.0, content)
            .width(Length::Fixed(340.0))
            .height(Length::Fill)
    ]
    .into()
}
