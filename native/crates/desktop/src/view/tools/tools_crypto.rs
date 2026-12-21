//! Design system controls for encryption settings and locally saved keys.

use crate::app::{tools::ToolsMsg, App, Msg};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, row};
use iced::{Element, Length};

/// Draws algorithm options, IV and AAD inputs, output format, RSA keys and saved keys.
pub(super) fn crypto_controls(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut controls = column![].spacing(ui::tokens::SP3);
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
        controls = controls.push(field(
            look,
            "Custom IV (hex, leave blank for random)",
            &app.tools.crypto_iv,
            "iv",
        ));
        if !matches!(app.tools.operation.as_str(), "aes-256-cbc" | "aes-256-ctr") {
            controls = controls.push(field(look, "AAD (optional)", &app.tools.crypto_aad, "aad"));
        }
        controls = controls.push(
            row![
                setting_toggle(
                    look,
                    "Combine IV + ciphertext + tag",
                    app.tools.crypto_combine,
                    "combine"
                ),
                setting_toggle(look, "Hex output", app.tools.crypto_hex_output, "hex"),
            ]
            .spacing(ui::tokens::SP4)
            .wrap(),
        );
    }
    if app.tools.operation == "rsa-oaep" {
        controls = controls
            .push(setting_toggle(
                look,
                "Hex output",
                app.tools.crypto_hex_output,
                "hex",
            ))
            .push(field(
                look,
                "RSA public key (PEM)",
                &app.tools.crypto_public_key,
                "public",
            ))
            .push(field(
                look,
                "RSA private key (PEM)",
                &app.tools.crypto_private_key,
                "private",
            ));
    }
    if matches!(app.tools.operation.as_str(), "pbkdf2-gcm" | "scrypt-gcm") {
        controls = controls.push(field(look, "Salt (hex)", &app.tools.crypto_salt, "salt"));
        let label = if app.tools.operation == "scrypt-gcm" {
            "Cost N"
        } else {
            "PBKDF2 iterations"
        };
        controls = controls.push(field(
            look,
            label,
            &app.tools.crypto_iterations,
            "iterations",
        ));
    }
    controls = controls.push(saved_keys(app, look));
    controls.into()
}

fn field<'a>(
    look: &Look,
    label: &'static str,
    value: &str,
    name: &'static str,
) -> Element<'a, Msg> {
    ui::field(look, label, value)
        .label(label)
        .on_input(move |value| Msg::Tools(ToolsMsg::CryptoField(name, value)))
        .into()
}

fn setting_toggle<'a>(
    look: &Look,
    label: &'static str,
    active: bool,
    name: &'static str,
) -> Element<'a, Msg> {
    row![
        ui::toggle(look, active, move |value| {
            Msg::Tools(ToolsMsg::CryptoField(name, value.to_string()))
        }),
        ui::t(look, Role::Label, label),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn saved_keys<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let mut rows = row![
        ui::field(look, "Saved key name", &app.tools.crypto_key_name)
            .label("Saved key name")
            .width(Length::Fixed(220.0))
            .on_input(|value| Msg::Tools(ToolsMsg::CryptoField("name", value))),
        ui::btn(look, Kind::Default, "Save key").on_press(Msg::Tools(ToolsMsg::SaveKey)),
        ui::btn(look, Kind::Default, "Refresh saved keys")
            .on_press(Msg::Tools(ToolsMsg::RefreshKeys)),
    ]
    .spacing(ui::tokens::SP2);
    for (name, algorithm) in &app.tools.crypto_saved_keys {
        let load_name = name.clone();
        let delete_name = name.clone();
        rows = rows
            .push(
                ui::btn(look, Kind::Default, format!("{name} · {algorithm}"))
                    .on_press(Msg::Tools(ToolsMsg::PickKey(load_name))),
            )
            .push(
                ui::btn(look, Kind::DangerQuiet, format!("Delete {name}"))
                    .on_press(Msg::Tools(ToolsMsg::AskDeleteKey(delete_name))),
            );
    }
    ui::section(look, "Saved keys", None, rows.wrap())
}

/// Draws the required named deletion prompt with a matching confirmation button.
pub(super) fn delete_confirmation(name: &str, look: &Look) -> Element<'static, Msg> {
    ui::confirm(
        look,
        ui::Verb::Delete,
        "saved key",
        name,
        "will be removed from this computer. Anything encrypted with it can only be read if you have another copy.",
        Msg::Tools(ToolsMsg::ConfirmDeleteKey(true)),
        Msg::Tools(ToolsMsg::ConfirmDeleteKey(false)),
    )
}
