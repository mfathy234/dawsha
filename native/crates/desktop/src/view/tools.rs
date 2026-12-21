//! The six developer tool pages and their local text editors.

use crate::app::{tools::ToolPage, App, Msg};
use crate::theme::{Palette, GAP};
use iced::widget::{
    button, column, container, row, scrollable, text, text::Span, text_editor, text_input, Space,
};
use iced::{Color, Element, Font, Length, Padding};

mod tools_crypto;

/// Draws the Tools workspace, including page navigation, text inputs and results.
pub(super) fn tools_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let nav = navigation(app, p);
    let actions = actions(app, p);
    let inputs = inputs(app, p);
    let result = result_panel(app, p);
    let mut content = column![nav, actions, inputs].spacing(10);
    if app.tools.page == ToolPage::Converter {
        content = content.push(converter_cards(app, p));
    }
    if app.tools.page == ToolPage::Encrypt {
        content = content.push(crypto_mode(app, p));
        content = content.push(tools_crypto::crypto_controls(app, p));
        if let Some(name) = app.tools.crypto_delete_pending.as_deref() {
            content = content.push(tools_crypto::delete_confirmation(name, p));
        }
    }
    if app.tools.page == ToolPage::Regex {
        content = content.push(regex_controls(app, p));
        content = content.push(text("Matches").size(13).color(p.text2)).push(
            container(highlighted_text(
                &app.tools.right.text(),
                &app.tools.regex_ranges,
                p,
            ))
            .padding(10)
            .width(Length::Fill)
            .style(move |_| crate::view::widgets::surface(p.well, None)),
        );
    }
    if app.tools.page == ToolPage::Diff {
        content = content
            .push(text("Side by side comparison").size(13).color(p.text2))
            .push(diff_preview(&app.tools.diff_rows, p));
    }
    container(
        content
            .push(text("Result").size(13).color(p.text2))
            .push(result)
            .padding(Padding::from([12.0, 16.0])),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn crypto_mode(app: &App, p: Palette) -> Element<'_, Msg> {
    [false, true]
        .into_iter()
        .fold(row![text("Mode").size(12)], |row, decrypt| {
            let active = app.tools.crypto_decrypt == decrypt;
            let label = if decrypt { "Decrypt" } else { "Encrypt" };
            row.push(
                button(text(label).size(12))
                    .style(move |_, status| crate::view::widgets::control(p, status, active))
                    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::CryptoMode(decrypt))),
            )
        })
        .into()
}

fn regex_controls(app: &App, p: Palette) -> Element<'_, Msg> {
    let flags = "gimsu"
        .chars()
        .fold(row![text("Flags").size(12)], |row, flag| {
            let selected = app.tools.regex_flags.contains(flag);
            row.push(
                button(text(flag.to_string()).size(12))
                    .style(move |_, status| crate::view::widgets::control(p, status, selected))
                    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::RegexFlag(flag))),
            )
        });
    let presets = dawsha_devtools::regex_presets().iter().fold(
        row![text("Presets").size(12)],
        |row, preset| {
            row.push(
                button(text(preset.label).size(12))
                    .style(move |_, status| crate::view::widgets::control(p, status, false))
                    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::RegexPreset(
                        preset.id.into(),
                    ))),
            )
        },
    );
    column![
        flags,
        presets,
        text_input("Replacement text", &app.tools.regex_replacement)
            .on_input(|value| Msg::Tools(crate::app::tools::ToolsMsg::RegexReplacement(value)))
    ]
    .spacing(6)
    .into()
}

fn converter_cards(app: &App, p: Palette) -> Element<'_, Msg> {
    let cards = [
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
    cards
        .into_iter()
        .fold(row![].spacing(GAP), |layout, (title, operations)| {
            let controls =
                operations
                    .iter()
                    .fold(row![].spacing(5), |controls, (label, operation)| {
                        let selected = app.tools.operation == *operation;
                        controls.push(
                            button(text(*label).size(11))
                                .style(move |_, status| {
                                    crate::view::widgets::control(p, status, selected)
                                })
                                .on_press(Msg::Tools(crate::app::tools::ToolsMsg::Operation(
                                    (*operation).into(),
                                ))),
                        )
                    });
            layout.push(
                container(column![text(title).size(13).color(p.text2), controls].spacing(7))
                    .padding(9)
                    .width(Length::Fill)
                    .style(move |_| crate::view::widgets::surface(p.well, None)),
            )
        })
        .into()
}

fn navigation(app: &App, p: Palette) -> Element<'_, Msg> {
    let pages = [
        (ToolPage::Jwt, "JWT decoder"),
        (ToolPage::Json, "JSON tools"),
        (ToolPage::Encrypt, "Encrypt & decrypt"),
        (ToolPage::Regex, "Regex tester"),
        (ToolPage::Diff, "Text diff"),
        (ToolPage::Converter, "Dev converter"),
    ];
    pages
        .into_iter()
        .fold(row![].spacing(6), |nav, (page, label)| {
            nav.push(
                button(text(label).size(13))
                    .padding(Padding::from([7.0, 12.0]))
                    .style(move |_, status| {
                        crate::view::widgets::control(p, status, app.tools.page == page)
                    })
                    .on_press(Msg::Tools(crate::app::tools::ToolsMsg::Select(page))),
            )
        })
        .into()
}

fn actions(app: &App, p: Palette) -> Element<'_, Msg> {
    let heading = pages_label(app.tools.page);
    let mut actions = row![text(heading).size(20), Space::new().width(Length::Fill)]
        .spacing(8)
        .align_y(iced::Alignment::Center);
    for (label, operation) in operations(app.tools.page) {
        let selected = app.tools.operation == *operation;
        actions = actions.push(
            button(text(*label).size(12))
                .padding(Padding::from([5.0, 9.0]))
                .style(move |_, status| crate::view::widgets::control(p, status, selected))
                .on_press(Msg::Tools(crate::app::tools::ToolsMsg::Operation(
                    (*operation).into(),
                ))),
        );
    }
    if app.tools.page == ToolPage::Encrypt {
        actions = actions.push(
            button(text("Generate key").size(12))
                .padding(Padding::from([5.0, 9.0]))
                .style(move |_, status| crate::view::widgets::control(p, status, false))
                .on_press(Msg::Tools(crate::app::tools::ToolsMsg::GenerateKey)),
        );
        actions = actions.push(
            button(text("Generate RSA pair + copy").size(12))
                .padding(Padding::from([5.0, 9.0]))
                .style(move |_, status| crate::view::widgets::control(p, status, false))
                .on_press(Msg::Tools(crate::app::tools::ToolsMsg::GenerateRsa)),
        );
    }
    actions.into()
}

fn inputs(app: &App, p: Palette) -> Element<'_, Msg> {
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
        ToolPage::Encrypt => {
            if matches!(app.tools.operation.as_str(), "pbkdf2-gcm" | "scrypt-gcm") {
                "Passphrase"
            } else if app.tools.operation == "fernet" {
                "Key (URL-safe Base64)"
            } else if app.tools.operation == "rsa-oaep" {
                "Key text"
            } else {
                "Key (hex)"
            }
        }
        ToolPage::Regex => "Test text",
        ToolPage::Diff => "Right text",
        _ => "Optional second input",
    };
    let left = editor(left_title, &app.tools.left, |action| {
        Msg::Tools(crate::app::tools::ToolsMsg::Left(action))
    });
    let right = editor(right_title, &app.tools.right, |action| {
        Msg::Tools(crate::app::tools::ToolsMsg::Right(action))
    });
    let show_right = matches!(
        app.tools.page,
        ToolPage::Json | ToolPage::Encrypt | ToolPage::Regex | ToolPage::Diff
    );
    if show_right {
        row![
            editor_panel(left_title, left, p),
            editor_panel(right_title, right, p)
        ]
        .spacing(GAP)
        .height(Length::FillPortion(3))
        .into()
    } else {
        row![editor_panel(left_title, left, p)]
            .height(Length::FillPortion(3))
            .into()
    }
}

fn result_panel(app: &App, p: Palette) -> Element<'_, Msg> {
    container(
        scrollable(
            text(app.tools.result.clone())
                .size(13)
                .font(iced::Font::MONOSPACE)
                .color(p.text)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
        .height(Length::Fill),
    )
    .padding(12)
    .width(Length::Fill)
    .height(Length::FillPortion(2))
    .style(move |_| crate::view::widgets::surface(p.well, None))
    .into()
}

fn highlighted_text(input: &str, ranges: &[(usize, usize)], p: Palette) -> Element<'static, Msg> {
    let spans = input
        .char_indices()
        .map(|(offset, ch)| {
            let marked = ranges
                .iter()
                .any(|(start, end)| offset >= *start && offset < *end);
            let span: Span<'static, ()> = Span::new(ch.to_string()).color(p.text);
            if marked {
                span.background(Color::from_rgb8(91, 69, 26))
            } else {
                span
            }
        })
        .collect::<Vec<_>>();
    text::Rich::with_spans(spans)
        .font(Font::MONOSPACE)
        .size(13)
        .into()
}

fn diff_preview(rows: &[dawsha_editor::SideRow], p: Palette) -> Element<'static, Msg> {
    let output = rows.iter().fold(column![].spacing(1), |output, line| {
        let cell = |value: Option<&(usize, String)>, background| {
            let content = value.map_or_else(String::new, |(number, text)| {
                format!("{:>4}  {}", number + 1, text)
            });
            container(text(content).font(Font::MONOSPACE).size(12).color(p.text))
                .width(Length::Fill)
                .padding(Padding::from([3.0, 6.0]))
                .style(move |_| crate::view::widgets::surface(background, None))
        };
        let (left, right) = match line.change {
            dawsha_editor::LineChange::Same => (p.well, p.well),
            dawsha_editor::LineChange::Added => (p.well, Color::from_rgb8(42, 78, 61)),
            dawsha_editor::LineChange::Removed => (Color::from_rgb8(88, 47, 50), p.well),
            dawsha_editor::LineChange::Changed => {
                (Color::from_rgb8(88, 47, 50), Color::from_rgb8(42, 78, 61))
            }
        };
        output.push(
            row![
                cell(line.left.as_ref(), left),
                cell(line.right.as_ref(), right)
            ]
            .spacing(2),
        )
    });
    container(scrollable(output).height(Length::Fill))
        .height(Length::FillPortion(2))
        .width(Length::Fill)
        .into()
}

fn editor<'a>(
    label: &'static str,
    content: &'a iced::widget::text_editor::Content,
    on_action: impl Fn(iced::widget::text_editor::Action) -> Msg + 'a,
) -> Element<'a, Msg> {
    text_editor(content)
        .on_action(on_action)
        .placeholder(label)
        .padding(10)
        .size(13)
        .into()
}

fn editor_panel<'a>(label: &'static str, editor: Element<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    container(column![text(label).size(12).color(p.text2), editor].spacing(6))
        .padding(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| crate::view::widgets::surface(p.well, None))
        .into()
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
        ToolPage::Jwt => &[],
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
        ToolPage::Regex => &[],
        ToolPage::Diff => &[],
        ToolPage::Converter => &[],
    }
}
