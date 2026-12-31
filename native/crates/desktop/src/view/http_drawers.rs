//! The status bar, the console below the request and the code snippet drawer.

use crate::app::http::results::ResultMsg;
use crate::app::http::{HttpMenu, HttpMsg, HttpPage, HttpState};
use crate::app::{App, Msg};
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

const BAR_HEIGHT: f32 = 28.0;

/// The code drawer gives way down to 240 px so the request beside it stays readable.
pub(super) fn drawer_width(app: &App) -> f32 {
    (app.window.width - app.sidebar_width() - 560.0).clamp(240.0, 340.0)
}
const SHORTCUTS: [(&str, &str); 10] = [
    ("Find request", "Ctrl P"),
    ("Next tab", "Ctrl Tab"),
    ("Send", "Ctrl Enter"),
    ("Save", "Ctrl S"),
    ("New request tab", "Ctrl T"),
    ("Close tab", "Ctrl W"),
    ("Switch environment", "Ctrl E"),
    ("Cancel a request", "Esc"),
    ("Console", "Ctrl Alt C"),
    ("Code snippet", "Ctrl Alt K"),
];

/// How much of the bar's right end Pip stands over, so the key list is not hidden under it.
fn pip_room(app: &App) -> f32 {
    if !app.settings.companion || app.http.code_open {
        return 0.0;
    }
    let (left, top) = crate::app::pip_place(app, std::time::Instant::now());
    let size = app.settings.pip.size.pixels();
    let over_bar =
        top + size > app.window.height - BAR_HEIGHT && left + size > app.window.width - size;
    if over_bar {
        (app.window.width - left + crate::app::pip_seat::beside(app, size)).max(0.0)
    } else {
        0.0
    }
}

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
                    ui::line(look, Role::MonoSm, Ink::Text3, crate::shortcuts::shown(key)),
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
    let mock = state
        .mocks
        .panels
        .iter()
        .find_map(|panel| panel.live)
        .map_or_else(
            || "Mock: off".to_owned(),
            |port| format!("localhost:{port}"),
        );
    let look_copy = *look;
    let summary = super::http_side::workspace_summary(app);
    let console_open = state.console_open;
    let pip_room = pip_room(app);
    // Narrow work areas drop the summary first, then the key list, as Dawsha 1 does.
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
            .padding(Padding {
                right: pip_room,
                ..Padding::ZERO
            })
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .into()
    });
    column![
        ui::card::seam(look),
        http_kit::fill(look.p.chrome, 0.0, bar)
            .height(Length::Fixed(BAR_HEIGHT))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .width(Length::Fill)
    ]
    .into()
}

fn drawer_head<'a>(
    look: &Look,
    title: &'static str,
    note: &'static str,
    action: Option<Element<'a, Msg>>,
    close: HttpMsg,
) -> Element<'a, Msg> {
    container(
        row![
            ui::line(look, Role::Label, Ink::Text, title),
            container(ui::line(look, Role::Caption, Ink::Text3, note))
                .width(Length::Fill)
                .clip(true),
        ]
        .push(action)
        .push(ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Close",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(close)),
        ))
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center),
    )
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]))
    .into()
}

/// One console line: when, what kind, what it says, and how it went.
fn console_line<'a>(look: &Look, entry: &Value) -> Element<'a, Msg> {
    let time = entry["at"]
        .as_i64()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map_or_else(String::new, |at| {
            at.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        });
    let kind = entry["kind"].as_str().unwrap_or("");
    let word: Element<'a, Msg> = match entry["method"].as_str() {
        Some(method) => http_kit::method_word(look, method),
        None => ui::line(look, Role::MonoSm, Ink::Text3, kind.to_owned()).into(),
    };
    let ink = if kind == "error" {
        Ink::Danger
    } else {
        Ink::Text2
    };
    let status = entry.get("status").map(|status| {
        let code = status.as_u64();
        http_kit::hued(
            look,
            if code.is_some_and(|code| code < 400) {
                http_kit::Hue::Green
            } else {
                http_kit::Hue::Red
            },
            code.map_or_else(|| "err".to_owned(), |code| code.to_string()),
        )
    });
    let ms = entry["ms"].as_f64().map(|ms| {
        ui::line(
            look,
            Role::MonoSm,
            Ink::Text3,
            super::http_response::format_ms(ms),
        )
    });
    row![
        ui::line(look, Role::MonoSm, Ink::Text3, time),
        container(word).width(Length::Fixed(56.0)),
        http_kit::elided(
            look,
            Role::MonoSm,
            ink,
            None,
            entry["text"].as_str().unwrap_or("")
        ),
    ]
    .push(status)
    .push(ms)
    .spacing(10)
    .align_y(Vertical::Center)
    .into()
}

/// The console under the work area: every request sent, with its script logs.
pub(super) fn console<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let mut lines = column![]
        .spacing(ui::tokens::SP_H)
        .padding(Padding::from([0.0, ui::tokens::SP3]));
    // Newest first, as it is logged.
    for entry in state.results.console.iter().rev() {
        lines = lines.push(console_line(look, entry));
    }
    if state.results.console.is_empty() {
        lines = lines.push(ui::line(
            look,
            Role::MonoSm,
            Ink::Text2,
            "Nothing yet. Send a request.",
        ));
    }
    let clear = ui::btn(look, Kind::Ghost, "Clear")
        .size(Size::Sm)
        .on_press(Msg::Http(HttpMsg::Results(ResultMsg::ClearConsole)));
    let content = column![
        drawer_head(
            look,
            "Console",
            "every request, with script logs",
            Some(clear.into()),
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

/// The code snippet drawer at the right side.
pub(super) fn code_drawer<'a>(state: &HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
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
    let code = state.code_text.clone();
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
                Msg::Http(HttpMsg::CopySnippet(code.clone()))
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
    let secrets = container(
        row![
            ui::switch::switch(look, state.include_secrets, |_| Msg::Http(
                HttpMsg::ToggleIncludeSecrets
            )),
            ui::line(
                look,
                Role::Secondary,
                Ink::Text2,
                "Include secrets when copying"
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center),
    )
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]));
    let content = column![
        drawer_head(look, "Code snippet", "", None, HttpMsg::ToggleCode),
        tools,
        secrets,
        container(well).padding(ui::tokens::SP3)
    ];
    row![
        ui::card::seam_v(look),
        http_kit::fill(look.p.chrome, 0.0, content)
            .width(Length::Fixed(width))
            .height(Length::Fill)
    ]
    .into()
}
