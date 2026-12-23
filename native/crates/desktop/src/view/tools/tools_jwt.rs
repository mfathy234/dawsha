//! The JWT decoder: the token box, what it says, and the signature check.

use super::tools_parts::{error_line, msg, note};
use super::Room;
use crate::app::{tools::ToolPage, tools::ToolResult, tools::ToolsMsg, App, Msg};
use crate::ui::{self, Ground, Ink, Kind, Look, Role, Tint};
use dawsha_devtools::{DecodedJwt, JwtState};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Padding};

const TOKEN_HEIGHT: f32 = 106.0;
const KEY_HEIGHT: f32 = 64.0;
/// Below this width Header and Payload stack.
const STACK_BELOW: f32 = 720.0;

pub(super) fn actions<'a>(look: &Look) -> Vec<Element<'a, Msg>> {
    vec![
        ui::btn(look, Kind::Default, "From request")
            .on_press(msg(ToolsMsg::JwtFromRequest))
            .into(),
        ui::btn(look, Kind::Default, "From response")
            .on_press(msg(ToolsMsg::JwtFromResponse))
            .into(),
        ui::btn(look, Kind::Ghost, "Clear")
            .on_press(msg(ToolsMsg::JwtClear))
            .into(),
    ]
}

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let state = app.tools.for_page(ToolPage::Jwt);
    let token = ui::area(
        look,
        &state.left,
        "Paste a token, with or without \"Bearer\"",
        |action| msg(ToolsMsg::Left(action)),
        TOKEN_HEIGHT,
        Ground::Well,
    );
    let mut page = column![token].spacing(ui::tokens::SP3);
    if state.left.is_empty() {
        return page.into();
    }
    match &state.result {
        ToolResult::Jwt(Ok(jwt)) => {
            page = page
                .push(summary(look, jwt))
                .push(parts(look, jwt, room))
                .push(verify(app, look));
        }
        ToolResult::Jwt(Err(error)) => page = page.push(error_line(look, error.clone())),
        _ => {}
    }
    page.into()
}

fn state_words(jwt: &DecodedJwt) -> (Tint, String) {
    let relative = |claim: &str| {
        jwt.times
            .iter()
            .find(|time| time.claim == claim)
            .map(|time| time.relative.clone())
    };
    match jwt.state {
        JwtState::Expired => (
            Tint::Bad,
            format!("Expired {}", relative("exp").unwrap_or_default()),
        ),
        JwtState::Valid => (
            Tint::Good,
            format!("Valid, expires {}", relative("exp").unwrap_or_default()),
        ),
        JwtState::NotYetValid => (
            Tint::Wait,
            format!(
                "Not valid yet, starts {}",
                relative("nbf").unwrap_or_else(|| "later".into())
            ),
        ),
        JwtState::NoExpiry => (Tint::Wait, "No expiry claim".into()),
    }
}

fn local(seconds: i64, fallback: &str) -> String {
    chrono::DateTime::from_timestamp(seconds, 0).map_or_else(
        || fallback.into(),
        |date| dawsha_devtools::local_text(&date.with_timezone(&chrono::Local)),
    )
}

fn summary<'a>(look: &Look, jwt: &DecodedJwt) -> Element<'a, Msg> {
    let (tint, words) = state_words(jwt);
    let mut line = row![ui::pill(look, tint, words, false)]
        .spacing(ui::tokens::SP4)
        .align_y(Alignment::Center);
    if let Some(alg) = jwt.header.get("alg").and_then(serde_json::Value::as_str) {
        line = line.push(ui::pill(look, Tint::Plain, alg, true));
    }
    for (claim, label) in [("exp", "Expires"), ("iat", "Issued"), ("nbf", "Not before")] {
        if let Some(time) = jwt.times.iter().find(|time| time.claim == claim) {
            line = line.push(
                row![
                    ui::line(look, Role::Secondary, Ink::Text3, label),
                    ui::line(
                        look,
                        Role::Secondary,
                        Ink::Text2,
                        format!("{} ({})", local(time.seconds, &time.iso), time.relative)
                    ),
                ]
                .spacing(ui::tokens::SP1),
            );
        }
    }
    line.wrap().into()
}

fn part<'a>(look: &Look, title: &'a str, value: &serde_json::Value, ink: Ink) -> Element<'a, Msg> {
    let text = ui::mono_block(look, ink, crate::app::tools::pretty(value));
    ui::surface_card(
        look,
        column![ui::t(look, Role::CardTitle, title), text].spacing(ui::tokens::SP2),
        ui::tokens::R_CARD,
    )
    .into()
}

fn parts<'a>(look: &Look, jwt: &DecodedJwt, room: Room) -> Element<'a, Msg> {
    let header = part(look, "Header", &jwt.header, Ink::Accent);
    let payload = part(look, "Payload", &jwt.payload, Ink::Working);
    if room.width < STACK_BELOW {
        return column![header, payload].spacing(ui::tokens::SP3).into();
    }
    row![
        container(header).width(Length::FillPortion(1)),
        container(payload).width(Length::FillPortion(2)),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn verify<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let key = ui::area(
        look,
        &app.tools.jwt_key,
        "Secret for HS256, HS384 and HS512, or a public key (PEM or JWK) for RS, PS and ES",
        |action| msg(ToolsMsg::JwtKeyEdit(action)),
        KEY_HEIGHT,
        Ground::Well,
    );
    let mut action =
        row![ui::btn(look, Kind::Default, "Verify signature").on_press(msg(ToolsMsg::VerifyJwt))]
            .spacing(ui::tokens::SP3)
            .align_y(Alignment::Center);
    if let Some(verdict) = &app.tools.jwt_verdict {
        let algorithm = match &app.tools.for_page(ToolPage::Jwt).result {
            ToolResult::Jwt(Ok(jwt)) => jwt
                .header
                .get("alg")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            _ => String::new(),
        };
        let (tint, words) = match verdict {
            Ok(true) => (
                Tint::Good,
                format!("The {algorithm} signature matches this key."),
            ),
            Ok(false) => (
                Tint::Bad,
                format!("The {algorithm} signature does not match this key."),
            ),
            Err(why) => (Tint::Wait, why.clone()),
        };
        action = action.push(ui::pill(look, tint, words, false));
    }
    let content = column![
        ui::t(look, Role::CardTitle, "Verify the signature"),
        note(
            look,
            "The signature is checked in this window with the key you paste. The key and the token are never sent anywhere and are not saved."
        ),
        key,
        container(action.wrap()).padding(Padding::ZERO),
    ]
    .spacing(ui::tokens::SP2);
    ui::surface_card(look, content, ui::tokens::R_CARD).into()
}
