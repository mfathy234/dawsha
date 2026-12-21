//! Crypto controls and saved-key confirmation for the Tools screen.

use super::super::widgets::{control, danger, primary};
use crate::app::{tools::ToolsMsg, App, Msg};
use crate::theme::{Palette, GAP};
use iced::widget::{button, column, row, text, text_input};
use iced::{Element, Length, Padding};

/// Draws algorithm options, IV and AAD inputs, output format, RSA keys and saved keys.
pub(super) fn crypto_controls(app: &App, p: Palette) -> Element<'static, Msg> {
    let mut controls = column![].spacing(6);
    if matches!(
        app.tools.operation.as_str(),
        "aes-256-gcm"
            | "aes-192-gcm"
            | "aes-128-gcm"
            | "aes-256-cbc"
            | "aes-256-ctr"
            | "chacha20-poly1305"
            | "pbkdf2-gcm"
            | "scrypt-gcm"
    ) {
        controls = controls.push(
            text_input(
                "Custom IV (hex, leave blank for random)",
                &app.tools.crypto_iv,
            )
            .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("iv", value))),
        );
        if !matches!(app.tools.operation.as_str(), "aes-256-cbc" | "aes-256-ctr") {
            controls = controls.push(
                text_input("AAD (optional)", &app.tools.crypto_aad)
                    .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("aad", value))),
            );
        }
        controls = controls.push(
            row![
                toggle(
                    "Combine IV + ciphertext + tag",
                    app.tools.crypto_combine,
                    "combine",
                    p
                ),
                toggle("Hex output", app.tools.crypto_hex_output, "hex", p),
            ]
            .spacing(GAP)
            .wrap(),
        );
    }
    if app.tools.operation == "rsa-oaep" {
        controls = controls.push(toggle("Hex output", app.tools.crypto_hex_output, "hex", p));
        controls = controls.push(
            text_input("RSA public key (PEM)", &app.tools.crypto_public_key)
                .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("public", value))),
        );
        controls = controls.push(
            text_input("RSA private key (PEM)", &app.tools.crypto_private_key)
                .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("private", value))),
        );
    }
    if matches!(app.tools.operation.as_str(), "pbkdf2-gcm" | "scrypt-gcm") {
        controls = controls.push(
            text_input("Salt (hex)", &app.tools.crypto_salt)
                .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("salt", value))),
        );
        let label = if app.tools.operation == "scrypt-gcm" {
            "Cost N"
        } else {
            "PBKDF2 iterations"
        };
        controls = controls.push(
            text_input(label, &app.tools.crypto_iterations)
                .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("iterations", value))),
        );
    }
    let mut saved = row![
        text_input("Saved key name", &app.tools.crypto_key_name)
            .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("name", value)))
            .width(Length::Fixed(190.0)),
        button(text("Save key").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| primary(p, s))
            .on_press(Msg::Tools(ToolsMsg::SaveKey)),
        button(text("Refresh saved keys").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
            .on_press(Msg::Tools(ToolsMsg::RefreshKeys))
    ]
    .spacing(5);
    for (name, algorithm) in app.tools.crypto_saved_keys.iter() {
        let load_name = name.clone();
        let delete_name = name.clone();
        saved = saved
            .push(
                button(text(format!("{} · {}", name, algorithm)).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Tools(ToolsMsg::PickKey(load_name))),
            )
            .push(
                button(text(format!("Delete {name}")).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| danger(p, s))
                    .on_press(Msg::Tools(ToolsMsg::AskDeleteKey(delete_name))),
            );
    }
    controls.push(saved.spacing(6).wrap()).into()
}

/// Draws the required named deletion prompt with a matching confirmation button.
pub(super) fn delete_confirmation(name: &str, p: Palette) -> Element<'static, Msg> {
    let name = name.to_owned();
    column![
        text(format!("Delete {name}? The saved key will be removed from this computer. Anything encrypted with it can only be read if you have another copy.")),
        row![
            button(text(format!("Delete {name}")).size(12)).padding(Padding::from([4.0, 10.0])).style(move |_, s| danger(p, s)).on_press(Msg::Tools(ToolsMsg::ConfirmDeleteKey(true))),
            button(text("Cancel").size(12)).padding(Padding::from([4.0, 10.0])).style(move |_, s| control(p, s, false)).on_press(Msg::Tools(ToolsMsg::ConfirmDeleteKey(false))),
        ].spacing(6).wrap(),
    ].spacing(5).into()
}

fn toggle(
    label: &'static str,
    active: bool,
    field: &'static str,
    p: Palette,
) -> Element<'static, Msg> {
    button(text(label).size(12))
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, active))
        .on_press(Msg::Tools(ToolsMsg::CryptoField(
            field,
            (!active).to_string(),
        )))
        .into()
}
