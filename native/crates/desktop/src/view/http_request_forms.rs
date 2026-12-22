//! The Authorization form and the request Settings.

use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::http_field::{self, CellStyle};
use crate::ui::{self, http_buttons, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

const AUTH_TYPES: [(&str, &str); 9] = [
    ("inherit", "Inherit from collection"),
    ("none", "No auth"),
    ("bearer", "Bearer token"),
    ("basic", "Basic auth"),
    ("apikey", "API key"),
    ("oauth2", "OAuth 2.0"),
    ("digest", "Digest"),
    ("aws", "AWS Signature"),
    ("ntlm", "NTLM"),
];

const GRANTS: [(&str, &str); 4] = [
    ("client_credentials", "Client credentials"),
    ("password", "Password credentials"),
    ("authorization_code", "Authorization code"),
    ("refresh_token", "Refresh token"),
];

pub(super) fn section(state: &HttpState) -> Value {
    serde_json::from_str(&state.section_editor.text()).unwrap_or(Value::Null)
}

pub(super) fn with(object: &Value, key: &str, value: Value) -> Msg {
    let mut next = object.clone();
    if let Some(fields) = next.as_object_mut() {
        fields.insert(key.to_owned(), value);
    }
    Msg::Http(HttpMsg::SetSectionData(next.to_string()))
}

fn label_of(list: &[(&str, &'static str)], value: &str) -> &'static str {
    list.iter()
        .find(|item| item.0 == value)
        .map_or(list[0].1, |item| item.1)
}

/// A button that opens a list of choices and writes the chosen one into `key`.
pub(super) fn choice<'a>(
    state: &HttpState,
    look: &Look,
    menu: HttpMenu,
    current: &str,
    list: &'static [(&'static str, &'static str)],
    width: Length,
    make: &dyn Fn(&str) -> Msg,
) -> Element<'a, Msg> {
    let popup = (state.menu == Some(menu)).then(|| {
        let items = list
            .iter()
            .map(|(value, label)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    *label,
                    None,
                    *value == current,
                    Some(make(value)),
                )
            })
            .collect();
        ui::menu(look, 220.0, items)
    });
    ui::hung_menu(
        http_buttons::drop_button(
            look,
            None,
            label_of(list, current),
            width,
            Msg::Http(HttpMsg::ToggleMenu(Some(menu))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    )
}

fn auth_fields(kind: &str, grant: &str) -> Vec<(&'static str, &'static str, bool, bool)> {
    match kind {
        "bearer" => vec![("token", "Token", true, false)],
        "basic" | "digest" => vec![
            ("username", "Username", false, false),
            ("password", "Password", true, false),
        ],
        "ntlm" => vec![
            ("username", "Username", false, false),
            ("password", "Password", true, false),
            ("domain", "Domain", false, true),
        ],
        "apikey" => vec![
            ("key", "Key", false, false),
            ("value", "Value", true, false),
        ],
        "aws" => vec![
            ("accessKey", "Access key", false, false),
            ("secretKey", "Secret key", true, false),
            ("region", "Region", false, false),
            ("service", "Service", false, false),
            ("sessionToken", "Session token", true, true),
        ],
        "oauth2" => {
            let mut fields = vec![("tokenUrl", "Access token URL", false, false)];
            if grant == "authorization_code" {
                fields.push(("authUrl", "Auth URL", false, true));
            }
            fields.push(("clientId", "Client ID", false, false));
            fields.push(("clientSecret", "Client secret", true, true));
            if grant == "password" {
                fields.push(("username", "Username", false, true));
                fields.push(("password", "Password", true, true));
            }
            fields.push(("scope", "Scope", false, true));
            fields.push(("tokenVariable", "Token variable", false, false));
            fields
        }
        _ => Vec::new(),
    }
}

/// The Authorization section: the type at the side and its fields beside it.
pub(super) fn authorization<'a>(state: &'a HttpState, look: &Look, width: f32) -> Element<'a, Msg> {
    let auth = section(state);
    let kind = auth["type"].as_str().unwrap_or("inherit");
    let grant = auth["grant"].as_str().unwrap_or("client_credentials");
    let narrow = width < 520.0;
    let picker = choice(
        state,
        look,
        HttpMenu::AuthType,
        kind,
        &AUTH_TYPES,
        Length::Fill,
        &|value| {
            let mut next = auth.clone();
            next["type"] = Value::String(value.to_owned());
            let defaults: &[(&str, &str)] = match value {
                "bearer" => &[("token", "{{token}}")],
                "apikey" => &[("addTo", "header")],
                "oauth2" => &[("grant", "client_credentials"), ("tokenVariable", "token")],
                _ => &[],
            };
            for (key, default) in defaults {
                if next.get(*key).is_none() {
                    next[*key] = Value::String((*default).to_owned());
                }
            }
            Msg::Http(HttpMsg::SetSectionData(next.to_string()))
        },
    );
    let side = column![
        ui::line(look, Role::Secondary, Ink::Text3, "Type"),
        picker,
        ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "Secrets come from the environment and are never written to the request file."
        ),
    ]
    .spacing(ui::tokens::SP2)
    .width(if narrow {
        Length::Fill
    } else {
        Length::Fixed(220.0)
    });
    let fields = auth_fields(kind, grant);
    let detail: Element<'a, Msg> = if fields.is_empty() {
        let note = match kind {
            "none" => "No Authorization header is sent.".to_owned(),
            "inherit" => inherited_note(state),
            _ => String::new(),
        };
        container(ui::tc(look, Role::Secondary, Ink::Text2, note))
            .padding(Padding::from([ui::tokens::SP5, 0.0]))
            .width(Length::Fill)
            .into()
    } else {
        let labelled = |label: &str, control: Element<'a, Msg>| -> Element<'a, Msg> {
            row![
                container(ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    label.to_owned()
                ))
                .width(Length::Fixed(110.0))
                .clip(true),
                control
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center)
            .into()
        };
        let mut rows = column![].spacing(ui::tokens::SP1);
        if kind == "oauth2" {
            let grants = choice(
                state,
                look,
                HttpMenu::Grant,
                grant,
                &GRANTS,
                Length::Shrink,
                &|value| with(&auth, "grant", Value::String(value.to_owned())),
            );
            rows = rows.push(labelled("Grant type", grants));
        }
        for (key, label, secret, optional) in fields {
            let object = auth.clone();
            let input = http_field::cell(
                look,
                if optional {
                    "Optional"
                } else {
                    "{{variable}} or a value"
                },
                auth[key].as_str().unwrap_or(""),
                &state.known_variables,
                CellStyle {
                    mono: true,
                    secure: secret && !auth[key].as_str().unwrap_or("").starts_with("{{"),
                    ..CellStyle::default()
                },
                Some(Box::new(move |text| {
                    with(&object, key, Value::String(text))
                })),
            );
            let well =
                http_kit::fill(look.p.well, ui::tokens::R_CONTROL, input).width(Length::Fill);
            rows = rows.push(labelled(label, well.into()));
        }
        if kind == "oauth2" {
            rows = rows.push(
                row![ui::btn(look, Kind::Default, "Get new access token")
                    .size(Size::Sm)
                    .on_press(Msg::Http(HttpMsg::FetchOAuthToken)),]
                .padding(Padding {
                    top: ui::tokens::SP2,
                    ..Padding::ZERO
                }),
            );
            rows = rows.push(ui::tc(
                look,
                Role::Caption,
                Ink::Text3,
                "The token is stored in a secret variable.",
            ));
        }
        http_kit::fill(look.p.raised, ui::tokens::R_CARD, rows)
            .padding(ui::tokens::SP3)
            .width(Length::Fill)
            .into()
    };
    let content: Element<'a, Msg> = if narrow {
        column![side, detail].spacing(ui::tokens::SP3).into()
    } else {
        row![side, detail].spacing(ui::tokens::SP4).into()
    };
    container(content).padding(ui::tokens::SP3).into()
}

fn inherited_note(state: &HttpState) -> String {
    let collection = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|item| item["id"].as_str() == state.collection_id.as_deref());
    match collection {
        Some(collection) if !state.request_is_new => format!(
            "This request uses the auth of {}: {}.",
            collection["name"].as_str().unwrap_or("the collection"),
            label_of(
                &AUTH_TYPES[1..],
                collection["auth"]["type"].as_str().unwrap_or("none")
            )
        ),
        _ => "This request has no collection yet, so no auth is inherited.".to_owned(),
    }
}

/// The Settings section: one setting per line.
pub(super) fn settings<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let settings = section(state);
    let flag = |key: &str, default: bool| settings[key].as_bool().unwrap_or(default);
    let verify = settings["verifySsl"].as_str() == Some("on");
    let line = |title: &'static str, note: &'static str, control: Element<'a, Msg>| {
        http_kit::ruled(
            look,
            container(
                row![
                    column![
                        ui::line(look, Role::Body, Ink::Text, title),
                        ui::tc(look, Role::Caption, Ink::Text3, note)
                    ]
                    .spacing(ui::tokens::SP_H)
                    .width(Length::Fill),
                    control
                ]
                .spacing(ui::tokens::SP3)
                .align_y(Vertical::Center),
            )
            .padding(Padding::from([10.0, ui::tokens::SP3])),
        )
    };
    let switch = |key: &'static str, on: bool| {
        let object = settings.clone();
        ui::toggle(look, on, move |next| with(&object, key, Value::Bool(next)))
    };
    let number = |key: &'static str, default: u64| -> Element<'a, Msg> {
        let object = settings.clone();
        let value = settings[key].as_u64().unwrap_or(default).to_string();
        let input = http_field::cell(
            look,
            "",
            &value,
            &[],
            CellStyle {
                mono: true,
                ..CellStyle::default()
            },
            Some(Box::new(move |text| {
                with(
                    &object,
                    key,
                    Value::from(text.trim().parse::<u64>().unwrap_or(0)),
                )
            })),
        );
        http_kit::fill(look.p.raised, ui::tokens::R_CONTROL, input)
            .width(Length::Fixed(90.0))
            .into()
    };
    let verify_object = settings.clone();
    let verify_switch = ui::toggle(look, verify, move |next| {
        with(
            &verify_object,
            "verifySsl",
            Value::String(if next { "on" } else { "auto" }.to_owned()),
        )
    });
    column![
        line(
            "Verify SSL certificates",
            if verify {
                "Always, for this request"
            } else {
                "Automatic: off for localhost, on everywhere else"
            },
            verify_switch
        ),
        line(
            "Follow redirects",
            "Up to the limit below, keeping the method on 307 and 308",
            switch("followRedirects", flag("followRedirects", true))
        ),
        line(
            "Send cookies from the jar",
            "Cookies set by earlier responses on the same host",
            switch("useCookieJar", flag("useCookieJar", true))
        ),
        line(
            "Encode URL automatically",
            "Percent-encode the path and query",
            switch("encodeUrl", flag("encodeUrl", true))
        ),
        line(
            "Use the system proxy",
            "Reads HTTPS_PROXY and the OS settings",
            switch("useSystemProxy", flag("useSystemProxy", false))
        ),
        line("Maximum redirects", "", number("maxRedirects", 10)),
        line("Timeout", "In milliseconds", number("timeoutMs", 30_000)),
    ]
    .into()
}
