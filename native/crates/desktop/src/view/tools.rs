//! The Tools page: a picker beside the active local developer tool.

use crate::app::{tools::ToolPage, App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Kind, Lead, Look, Role, Severity, Size, Tone};
use iced::widget::{column, container, row};
use iced::{Element, Length};

mod tools_crypto;

/// Draws the Tools workspace with its tool picker, inputs and result well.
pub(super) fn tools_view(app: &App, palette: Palette) -> Element<'_, Msg> {
    let look = Look::new(palette);
    let picker = tool_picker(app, &look);
    let active = active_tool(app, &look);
    ui::page_fixed(
        row![picker, active]
            .spacing(ui::tokens::SP4)
            .height(Length::Fill),
    )
}

fn tool_picker<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let tools = [
        (ToolPage::Jwt, "JWT decoder", ui::icons::SOLUTION),
        (ToolPage::Json, "JSON tools", ui::icons::CODE),
        (ToolPage::Encrypt, "Encrypt & decrypt", ui::icons::LINK_ON),
        (ToolPage::Regex, "Regex tester", ui::icons::SEARCH),
        (ToolPage::Diff, "Text diff", ui::icons::DIFF),
        (ToolPage::Converter, "Dev converter", ui::icons::TERMINAL),
    ];
    let mut rows = column![ui::group_header(look, "Tools", Vec::new())].spacing(ui::tokens::SP1);
    for (page, label, icon) in tools {
        rows = rows.push(
            ui::list_row(look, label)
                .lead(Lead::Icon(icon))
                .selected(app.tools.page == page)
                .on_press(Msg::Tools(crate::app::tools::ToolsMsg::Select(page))),
        );
    }
    container(ui::scroll(look, rows))
        .width(Length::Fixed(228.0))
        .height(Length::Fill)
        .into()
}

fn active_tool<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut body = column![
        tool_heading(app, look),
        action_row(app, look),
        inputs(app, look)
    ]
    .spacing(ui::tokens::SP4);
    match app.tools.page {
        ToolPage::Encrypt => {
            body = body
                .push(crypto_mode(app, look))
                .push(tools_crypto::crypto_controls(app, look));
            if let Some(name) = app.tools.crypto_delete_pending.as_deref() {
                body = body.push(tools_crypto::delete_confirmation(name, look));
            }
        }
        ToolPage::Regex => body = body.push(regex_controls(app, look)),
        ToolPage::Converter => body = body.push(converter_controls(app, look)),
        ToolPage::Jwt | ToolPage::Json | ToolPage::Diff => {}
    }
    let content = column![body, result_panel(app, look)].spacing(ui::tokens::SP4);
    ui::card(look, ui::scroll(look, content))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn tool_heading<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    ui::page_header(look, pages_label(app.tools.page), None, Vec::new())
}

fn action_row<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let mut controls = row![].spacing(ui::tokens::SP2);
    for (label, operation) in operations(app.tools.page) {
        controls = controls.push(operation_chip(
            look,
            label,
            app.tools.operation == *operation,
            (*operation).into(),
        ));
    }
    if app.tools.page == ToolPage::Encrypt {
        controls = controls
            .push(
                ui::btn(look, Kind::Primary, "Generate key")
                    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::GenerateKey)),
            )
            .push(
                ui::btn(look, Kind::Default, "Generate RSA pair + copy")
                    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::GenerateRsa)),
            );
    }
    container(controls.wrap()).width(Length::Fill).into()
}

fn operation_chip<'a>(
    look: &Look,
    label: &'static str,
    selected: bool,
    operation: String,
) -> Element<'a, Msg> {
    ui::chip::<Msg>(
        look,
        if selected {
            Tone::Accent
        } else {
            Tone::Neutral
        },
        label,
    )
    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::Operation(
        operation,
    )))
    .into()
}

fn inputs<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let left_title = match app.tools.page {
        ToolPage::Jwt => "Token",
        ToolPage::Json => "Original JSON",
        ToolPage::Encrypt => {
            if app.tools.crypto_decrypt {
                "Ciphertext"
            } else {
                "Plaintext"
            }
        }
        ToolPage::Regex => "Pattern",
        ToolPage::Diff => "Left text",
        ToolPage::Converter => "Timestamp, cron expression or text",
    };
    let right_title = match app.tools.page {
        ToolPage::Json => "Modified JSON",
        ToolPage::Encrypt => crypto_input_title(app),
        ToolPage::Regex => "Test text",
        ToolPage::Diff => "Right text",
        _ => "Optional second input",
    };
    let left = editor_panel(look, left_title, &app.tools.left, |action| {
        Msg::Tools(crate::app::tools::ToolsMsg::Left(action))
    });
    let show_right = matches!(
        app.tools.page,
        ToolPage::Json | ToolPage::Encrypt | ToolPage::Regex | ToolPage::Diff
    );
    let mut editors = row![left].spacing(ui::tokens::SP3);
    if show_right {
        editors = editors.push(editor_panel(
            look,
            right_title,
            &app.tools.right,
            |action| Msg::Tools(crate::app::tools::ToolsMsg::Right(action)),
        ));
    }
    editors.wrap().into()
}

fn crypto_input_title(app: &App) -> &'static str {
    match app.tools.operation.as_str() {
        "pbkdf2-gcm" | "scrypt-gcm" => "Passphrase",
        "fernet" => "Key (URL-safe Base64)",
        "rsa-oaep" => "Key text",
        _ => "Key (hex)",
    }
}

fn editor_panel<'a>(
    look: &Look,
    label: &'static str,
    content: &'a iced::widget::text_editor::Content,
    on_action: impl Fn(iced::widget::text_editor::Action) -> Msg + 'a,
) -> Element<'a, Msg> {
    let editor = ui::code_editor(look, content, on_action, 180.0);
    ui::section(look, label, None, editor)
}

fn result_panel<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let copy = ui::icon_btn(
        look,
        ui::icons::COPY,
        "Copy result",
        ui::IconSize::Md,
        false,
        Some(Msg::Tools(crate::app::tools::ToolsMsg::Computed(
            0,
            app.tools.result.clone(),
            Vec::new(),
            Vec::new(),
        ))),
    );
    let output: Element<'a, Msg> = if looks_like_error(&app.tools.result) {
        ui::callout(look, Severity::Error, app.tools.result.clone(), None)
    } else {
        let well = container(ui::t(look, Role::Mono, app.tools.result.clone()))
            .width(Length::Fill)
            .padding(ui::tokens::SP3);
        ui::card(look, well).into()
    };
    ui::card_headed(look, "Result", vec![copy], output)
        .width(Length::Fill)
        .into()
}

fn looks_like_error(result: &str) -> bool {
    [
        "Invalid ",
        "Modified JSON is invalid:",
        "Unsupported ",
        "Could not ",
    ]
    .iter()
    .any(|prefix| result.starts_with(prefix))
}

fn crypto_mode<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    ui::segmented(
        look,
        ui::SegStyle::Quiet,
        false,
        vec![
            ui::segment(
                "Encrypt",
                !app.tools.crypto_decrypt,
                Msg::Tools(crate::app::tools::ToolsMsg::CryptoMode(false)),
            ),
            ui::segment(
                "Decrypt",
                app.tools.crypto_decrypt,
                Msg::Tools(crate::app::tools::ToolsMsg::CryptoMode(true)),
            ),
        ],
    )
}

fn regex_controls<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let mut flags = row![ui::t(look, Role::Secondary, "Flags")].spacing(ui::tokens::SP2);
    for flag in "gimsu".chars() {
        flags = flags.push(
            ui::chip::<Msg>(
                look,
                if app.tools.regex_flags.contains(flag) {
                    Tone::Accent
                } else {
                    Tone::Muted
                },
                flag.to_string(),
            )
            .mono()
            .on_press(Msg::Tools(crate::app::tools::ToolsMsg::RegexFlag(flag))),
        );
    }
    let mut presets = row![ui::t(look, Role::Secondary, "Presets")].spacing(ui::tokens::SP2);
    for preset in dawsha_devtools::regex_presets() {
        presets = presets.push(
            ui::btn(look, Kind::Default, preset.label)
                .size(Size::Sm)
                .on_press(Msg::Tools(crate::app::tools::ToolsMsg::RegexPreset(
                    preset.id.into(),
                ))),
        );
    }
    let replacement = ui::field(look, "Replacement text", &app.tools.regex_replacement)
        .label("Replacement")
        .on_input(|value| Msg::Tools(crate::app::tools::ToolsMsg::RegexReplacement(value)));
    column![flags.wrap(), presets.wrap(), replacement]
        .spacing(ui::tokens::SP2)
        .into()
}

fn converter_controls<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let groups = [
        (
            "Timestamps",
            &[("Convert timestamp", "timestamp")] as &[(&str, &str)],
        ),
        ("Cron expression", &[("Describe schedule", "cron")]),
        (
            "Encodings",
            &[
                ("Base64", "base64"),
                ("Decode Base64", "decode64"),
                ("URL", "url"),
                ("Decode URL", "decode_url"),
                ("Hex", "hex"),
                ("Decode Hex", "decode_hex"),
            ],
        ),
    ];
    let mut layout = column![].spacing(ui::tokens::SP2);
    for (title, operations) in groups {
        let mut choices = row![].spacing(ui::tokens::SP1);
        for (label, operation) in operations {
            choices = choices.push(operation_chip(
                look,
                label,
                app.tools.operation == *operation,
                (*operation).into(),
            ));
        }
        layout = layout.push(ui::section(look, title, None, choices.wrap()));
    }
    layout.into()
}

fn pages_label(page: ToolPage) -> &'static str {
    match page {
        ToolPage::Jwt => "JWT decoder",
        ToolPage::Json => "JSON tools",
        ToolPage::Encrypt => "Encrypt & decrypt",
        ToolPage::Regex => "Regex tester",
        ToolPage::Diff => "Text diff",
        ToolPage::Converter => "Dev converter",
    }
}

fn operations(page: ToolPage) -> &'static [(&'static str, &'static str)] {
    match page {
        ToolPage::Jwt | ToolPage::Regex | ToolPage::Diff | ToolPage::Converter => &[],
        ToolPage::Json => &[
            ("Format", "format"),
            ("Minify", "minify"),
            ("Compare", "compare"),
        ],
        ToolPage::Encrypt => &[
            ("AES-256-GCM", "aes-256-gcm"),
            ("AES-192-GCM", "aes-192-gcm"),
            ("AES-128-GCM", "aes-128-gcm"),
            ("AES-256-CBC", "aes-256-cbc"),
            ("AES-256-CTR", "aes-256-ctr"),
            ("ChaCha20-Poly1305", "chacha20-poly1305"),
            ("AES-GCM + PBKDF2", "pbkdf2-gcm"),
            ("AES-GCM + scrypt", "scrypt-gcm"),
            ("Fernet", "fernet"),
            ("RSA-OAEP", "rsa-oaep"),
            ("Base64", "base64"),
            ("Base64URL", "base64url"),
            ("URL", "url"),
            ("Hex", "hex"),
            ("SHA-1", "sha1"),
            ("SHA-256", "sha256"),
            ("SHA-512", "sha512"),
            ("MD5", "md5"),
            ("HMAC-256", "hmac256"),
            ("HMAC-512", "hmac512"),
        ],
    }
}
