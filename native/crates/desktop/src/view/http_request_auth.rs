//! The Authorization form.

use super::request_forms::{choice, label_of, section, with, AUTH_TYPES};
use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::http_field::{self, CellStyle};
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

const GRANTS: [(&str, &str); 4] = [
    ("client_credentials", "Client credentials"),
    ("password", "Password credentials"),
    ("authorization_code", "Authorization code"),
    ("refresh_token", "Refresh token"),
];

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
        // Beside the response the pane can be too thin for a label and its field on one line.
        let thin = width < 330.0;
        let labelled = |label: &str, control: Element<'a, Msg>| -> Element<'a, Msg> {
            let name = ui::line(look, Role::Secondary, Ink::Text2, label.to_owned());
            if thin {
                return column![name, control].spacing(ui::tokens::SP_H).into();
            }
            row![
                container(name).width(Length::Fixed(110.0)).clip(true),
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
            let literal = secret && {
                let value = auth[key].as_str().unwrap_or("");
                !value.is_empty() && !value.starts_with("{{")
            };
            let shown = state
                .revealed
                .as_ref()
                .is_some_and(|(tab, field)| *tab == state.request_tab_id && field.as_str() == key);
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
                    secure: secret && !shown && !auth[key].as_str().unwrap_or("").starts_with("{{"),
                    ..CellStyle::default()
                },
                Some(Box::new(move |text| {
                    with(&object, key, Value::String(text))
                })),
            );
            let well =
                http_kit::fill(look.p.well, ui::tokens::R_CONTROL, input).width(Length::Fill);
            let eye = literal.then(|| {
                ui::icon_btn(
                    look,
                    ui::icons::EYE,
                    if shown { "Hide" } else { "Show" },
                    ui::IconSize::Sm,
                    shown,
                    Some(Msg::Http(HttpMsg::RevealSecret(key.to_owned()))),
                )
            });
            let control = row![well]
                .push(eye)
                .spacing(ui::tokens::SP_H)
                .align_y(Vertical::Center);
            rows = rows.push(labelled(label, control.into()));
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
