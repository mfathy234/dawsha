//! The key and IV sections of Encrypt & decrypt, and the saved keys with their two dialogs.

use super::tools_crypto::section;
use super::tools_parts::{error_line, heading, msg, note, pair};
use crate::app::{tools::ToolPage, tools::ToolsMsg, App, Msg};
use crate::ui::{self, ChoiceStyle, Ground, Ink, Kind, Look, Role};
use dawsha_devtools::{Algorithm, CipherKind};
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};

const SAVED_WIDTH: f32 = 240.0;
const PEM_HEIGHT: f32 = 150.0;

fn saved_menu<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut items: Vec<Element<'a, Msg>> = Vec::new();
    let keys = &app.tools.crypto_saved_keys;
    if keys.is_empty() {
        items.push(
            container(note(look, "No saved keys yet"))
                .padding(Padding::from([ui::tokens::SP2, 10.0]))
                .into(),
        );
    }
    for (name, _) in keys {
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            ui::fit_text(name, 28),
            None,
            app.tools.crypto_loaded.as_deref() == Some(name.as_str()),
            Some(msg(ToolsMsg::PickKey(name.clone()))),
        ));
    }
    if !keys.is_empty() {
        items.push(ui::menu_separator(look));
    }
    for (name, _) in keys {
        items.push(
            ui::btn(
                look,
                Kind::DangerQuiet,
                format!("Delete {}…", ui::fit_text(name, 24)),
            )
            .fill()
            .on_press(msg(ToolsMsg::AskDeleteKey(name.clone())))
            .into(),
        );
    }
    ui::dropdown_panel(look, SAVED_WIDTH, items)
}

/// Generate, Saved keys and Save key.
fn actions<'a>(
    app: &'a App,
    look: &Look,
    label: &'static str,
    generate: ToolsMsg,
) -> Element<'a, Msg> {
    let open = app.tools.crypto_saved_open;
    let saved = ui::dropdown(
        ui::list_button(
            look,
            app.tools
                .crypto_loaded
                .as_deref()
                .map_or_else(|| "Saved keys".into(), |name| ui::fit_text(name, 18)),
            open,
            false,
            Ground::Pane,
            msg(ToolsMsg::SavedMenu(!open)),
        ),
        open.then(|| saved_menu(app, look)),
        msg(ToolsMsg::SavedMenu(false)),
    );
    row![
        ui::btn(look, Kind::Default, label)
            .icon(ui::icons::REFRESH)
            .on_press(msg(generate)),
        saved,
        ui::btn(look, Kind::Default, "Save key")
            .icon(ui::icons::KEY_SMALL)
            .on_press(msg(ToolsMsg::NameKey(true))),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

fn labelled<'a>(look: &Look, label: &'a str, field: Element<'a, Msg>) -> Element<'a, Msg> {
    column![ui::t(look, Role::Label, label), field]
        .spacing(ui::tokens::SP2)
        .into()
}

fn input<'a>(
    look: &Look,
    placeholder: impl Into<String>,
    value: &str,
    name: &'static str,
) -> ui::field::Field<'a, Msg> {
    ui::field(look, placeholder, value.to_owned())
        .height(34.0)
        .on_pane()
        .on_input(move |value| msg(ToolsMsg::CryptoField(name, value)))
}

/// The hint under the key, then what is wrong or right about it.
fn verdict<'a>(app: &'a App, look: &Look, chosen: &Algorithm) -> Element<'a, Msg> {
    let tools = &app.tools;
    let pem = if tools.crypto_decrypt {
        tools.crypto_private_key.text()
    } else {
        tools.crypto_public_key.text()
    };
    let info = dawsha_devtools::key_info(
        chosen,
        tools.crypto_decrypt,
        &tools.crypto_key,
        tools.crypto_key_b64,
        &pem,
    );
    let mut lines = column![note(look, info.hint)].spacing(ui::tokens::SP1);
    if let Some(error) = info.error {
        lines = lines.push(error_line(look, error));
    } else if info.ok {
        lines = lines.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Accent,
            "Length is right.",
        ));
    }
    lines.into()
}

fn pem<'a>(
    look: &Look,
    label: &'a str,
    content: &'a iced::widget::text_editor::Content,
    placeholder: &'a str,
    which: &'static str,
) -> Element<'a, Msg> {
    let area = ui::area(
        look,
        content,
        placeholder,
        move |action| msg(ToolsMsg::CryptoKeyEdit(which, action)),
        PEM_HEIGHT,
        Ground::Pane,
    );
    labelled(look, label, area)
}

pub(super) fn key_section<'a>(
    app: &'a App,
    look: &Look,
    chosen: &'static Algorithm,
) -> Option<Element<'a, Msg>> {
    let tools = &app.tools;
    let kind = chosen.kind;
    if kind == CipherKind::Rsa {
        let public = pem(
            look,
            "Public key",
            &tools.crypto_public_key,
            "-----BEGIN PUBLIC KEY-----",
            "public",
        );
        let private = pem(
            look,
            "Private key",
            &tools.crypto_private_key,
            "-----BEGIN PRIVATE KEY-----",
            "private",
        );
        return Some(section(
            look,
            column![
                heading(look, "Keys", Vec::new()),
                pair(false, public, private),
                verdict(app, look, chosen),
                actions(app, look, "Generate key pair", ToolsMsg::GenerateRsa)
            ],
        ));
    }
    if kind.passphrase() {
        let pass = input(look, "", &tools.crypto_passphrase, "passphrase").secure();
        let cost = if kind == CipherKind::Scrypt {
            "Cost (N)"
        } else {
            "Iterations"
        };
        let derive = row![
            container(labelled(
                look,
                "Salt (hex)",
                input(look, "", &tools.crypto_salt, "salt").mono().into()
            ))
            .width(Length::FillPortion(2)),
            container(labelled(
                look,
                cost,
                input(look, "", &tools.crypto_iterations, "iterations").into()
            ))
            .width(Length::FillPortion(1)),
        ]
        .spacing(ui::tokens::SP2);
        return Some(section(
            look,
            column![
                heading(look, "Passphrase", Vec::new()),
                pass,
                verdict(app, look, chosen),
                derive,
                actions(app, look, "New salt", ToolsMsg::NewSalt)
            ],
        ));
    }
    if !kind.keyed() {
        return None;
    }
    let format: Element<'a, Msg> = if kind == CipherKind::Fernet {
        note(look, "Base64url")
    } else {
        let base64 = tools.crypto_key_b64;
        ui::choice(
            look,
            ChoiceStyle::Framed,
            vec![
                (
                    "Hex",
                    !base64,
                    msg(ToolsMsg::CryptoField("keyformat", "hex".into())),
                ),
                (
                    "Base64",
                    base64,
                    msg(ToolsMsg::CryptoField("keyformat", "base64".into())),
                ),
            ],
        )
    };
    Some(section(
        look,
        column![
            heading(look, "Key", vec![format]),
            input(look, "", &tools.crypto_key, "key").mono(),
            verdict(app, look, chosen),
            actions(app, look, "Generate key", ToolsMsg::GenerateKey)
        ],
    ))
}

pub(super) fn iv_section<'a>(
    app: &'a App,
    look: &Look,
    chosen: &'static Algorithm,
) -> Option<Element<'a, Msg>> {
    let kind = chosen.kind;
    if !kind.uses_iv() {
        return None;
    }
    let tools = &app.tools;
    let custom = tools.crypto_iv_custom;
    let size = dawsha_devtools::iv_length(kind);
    let mode = ui::choice(
        look,
        ChoiceStyle::Framed,
        vec![
            (
                "Auto",
                !custom,
                msg(ToolsMsg::CryptoField("ivmode", "auto".into())),
            ),
            (
                "Custom",
                custom,
                msg(ToolsMsg::CryptoField("ivmode", "custom".into())),
            ),
        ],
    );
    let hint = if custom {
        format!("{size} bytes · {} hex characters", size * 2)
    } else if tools.crypto_decrypt {
        "Read from the front of the data. Tick Combine below.".into()
    } else {
        format!("A fresh random {size}-byte value for every message.")
    };
    let mut content = column![heading(look, "IV / nonce", vec![mode])];
    if custom {
        content = content.push(
            input(
                look,
                format!("{} hex characters", size * 2),
                &tools.crypto_iv,
                "iv",
            )
            .mono(),
        );
    }
    content = content.push(note(look, hint));
    if kind.uses_aad() {
        content = content.push(labelled(
            look,
            "AAD (optional)",
            input(
                look,
                "Extra text that must match when decrypting",
                &tools.crypto_aad,
                "aad",
            )
            .into(),
        ));
    }
    content = content.push(ui::check(
        look,
        "Combine IV + ciphertext + tag",
        tools.crypto_combine,
        |on| msg(ToolsMsg::CryptoField("combine", on.to_string())),
    ));
    Some(section(look, content))
}

/// Lays the "Save key" and delete dialogs over the page when one is open.
pub(super) fn dialogs<'a>(app: &'a App, look: &Look, page: Element<'a, Msg>) -> Element<'a, Msg> {
    if app.tools.page != ToolPage::Encrypt {
        return page;
    }
    if app.tools.crypto_naming {
        let cancel = msg(ToolsMsg::NameKey(false));
        let name = ui::field(look, "", app.tools.crypto_key_name.clone())
            .label("Name")
            .help("The key is encrypted on this machine. It is never sent anywhere or logged.")
            .error(app.tools.crypto_name_error.clone())
            .on_input(|value| msg(ToolsMsg::CryptoField("name", value)))
            .on_submit(msg(ToolsMsg::SaveKey));
        let dialog = ui::dialog_frame(
            look,
            "Save key",
            name.into(),
            vec![
                ui::btn(look, Kind::Default, "Cancel")
                    .on_press(cancel.clone())
                    .into(),
                ui::btn(look, Kind::Primary, "Save key")
                    .on_press(msg(ToolsMsg::SaveKey))
                    .into(),
            ],
        );
        return ui::modal(look, page, dialog, cancel);
    }
    let Some(name) = &app.tools.crypto_delete_pending else {
        return page;
    };
    let keep = msg(ToolsMsg::ConfirmDeleteKey(false));
    let body = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        format!(
            "The saved key {name} will be removed from this computer. Anything encrypted with it can only be read if you still have the key somewhere else."
        ),
    )
    .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
    let dialog = ui::dialog_frame(
        look,
        format!("Delete {name}?"),
        body.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(keep.clone())
                .into(),
            ui::btn(look, Kind::Danger, format!("Delete {name}"))
                .on_press(msg(ToolsMsg::ConfirmDeleteKey(true)))
                .into(),
        ],
    );
    ui::modal(look, page, dialog, keep)
}
