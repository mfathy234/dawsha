//! Encrypt & decrypt: the setup column and the input and output columns.

use super::tools_crypto_key::{iv_section, key_section};
use super::tools_parts::{heading, msg, note};
use super::Room;
use crate::app::{tools::ToolPage, tools::ToolResult, tools::ToolsMsg, App, Msg};
use crate::ui::{self, ChoiceStyle, Ground, Ink, Kind, Look, Role};
use dawsha_devtools::{algorithm, Algorithm, CipherKind};
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};

/// Below this pane width the setup sits above the input and output.
const ONE_COLUMN_BELOW: f32 = 760.0;
/// The input and output sit side by side from this width of their area.
const IO_COLUMNS_FROM: f32 = 740.0;
const SETUP_WIDTH: f32 = 440.0;
const SETUP_MIN: f32 = 300.0;
const GAP: f32 = 20.0;
const MENU_WIDTH: f32 = 270.0;

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let chosen = algorithm(&app.tools.for_page(ToolPage::Encrypt).operation);
    let single = room.pane <= ONE_COLUMN_BELOW;
    let setup_width = if single {
        room.width
    } else {
        (room.width - GAP - 360.0).clamp(SETUP_MIN, SETUP_WIDTH)
    };
    let main_width = if single {
        room.width
    } else {
        room.width - setup_width - GAP
    };
    let setup = setup(app, look, chosen);
    let main = main(app, look, chosen, main_width, room);
    if single {
        return column![setup, main].spacing(GAP).into();
    }
    row![
        container(setup).width(Length::Fixed(setup_width)),
        container(main).width(Length::Fill)
    ]
    .spacing(GAP)
    .into()
}

pub(super) fn section<'a>(look: &Look, content: iced::widget::Column<'a, Msg>) -> Element<'a, Msg> {
    ui::well_card(look, content.spacing(ui::tokens::SP2), ui::tokens::R_CARD)
        .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP4]))
        .into()
}

fn algorithm_menu<'a>(look: &Look, chosen: &Algorithm) -> Element<'a, Msg> {
    let mut items: Vec<Element<'a, Msg>> = Vec::new();
    let mut group = "";
    for entry in dawsha_devtools::algorithms() {
        if entry.group != group {
            group = entry.group;
            items.push(ui::menu_group(look, group));
        }
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            entry.name,
            entry.tag.map(Into::into),
            entry.id == chosen.id,
            Some(msg(ToolsMsg::Operation(entry.id.into()))),
        ));
    }
    ui::dropdown_panel(look, MENU_WIDTH, items)
}

fn setup<'a>(app: &'a App, look: &Look, chosen: &'static Algorithm) -> Element<'a, Msg> {
    let decrypt = app.tools.crypto_decrypt;
    let mode = ui::choice(
        look,
        ChoiceStyle::Wide,
        vec![
            ("Encrypt", !decrypt, msg(ToolsMsg::CryptoMode(false))),
            ("Decrypt", decrypt, msg(ToolsMsg::CryptoMode(true))),
        ],
    );
    let open = app.tools.crypto_picker_open;
    let pick = ui::dropdown(
        ui::list_button(
            look,
            chosen.label(),
            open,
            true,
            Ground::Pane,
            msg(ToolsMsg::CryptoPicker(!open)),
        ),
        open.then(|| algorithm_menu(look, chosen)),
        msg(ToolsMsg::CryptoPicker(false)),
    );
    let mut setup = column![section(look, column![mode, pick, note(look, chosen.help)])]
        .spacing(ui::tokens::SP3);
    if let Some(keys) = key_section(app, look, chosen) {
        setup = setup.push(keys);
    }
    if let Some(iv) = iv_section(app, look, chosen) {
        setup = setup.push(iv);
    }
    setup
        .push(
            container(note(
                look,
                "Runs locally. Keys are never sent anywhere or logged.",
            ))
            .padding(Padding::from([0.0, ui::tokens::SP1])),
        )
        .into()
}

/// How tall the setup column is for this algorithm, so the text boxes can match it.
fn setup_height(app: &App, kind: CipherKind) -> f32 {
    let mut tall = 150.0;
    if kind.passphrase() {
        tall += 210.0;
    } else if kind == CipherKind::Rsa {
        tall += 300.0;
    } else if kind.keyed() {
        tall += 180.0;
    }
    if kind.uses_iv() {
        tall += 120.0;
        if app.tools.crypto_iv_custom {
            tall += 42.0;
        }
        if kind.uses_aad() {
            tall += 62.0;
        }
    }
    tall
}

fn format_choice<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let hex = app.tools.crypto_hex_output;
    ui::choice(
        look,
        ChoiceStyle::Framed,
        vec![
            (
                "Base64",
                !hex,
                msg(ToolsMsg::CryptoField("hex", "false".into())),
            ),
            ("Hex", hex, msg(ToolsMsg::CryptoField("hex", "true".into()))),
        ],
    )
}

/// The line under the output: why there is none, or the IV to keep.
fn status<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let state = app.tools.for_page(ToolPage::Encrypt);
    if state.left.is_empty() {
        return None;
    }
    match &state.result {
        ToolResult::Encrypt(Err(error)) => {
            let ink = if error.soft { Ink::Needs } else { Ink::Danger };
            Some(ui::tc(look, Role::Secondary, ink, error.message.clone()).into())
        }
        ToolResult::Encrypt(Ok(done)) => done.iv.as_ref().map(|iv| {
            column![
                row![
                    ui::line(look, Role::Secondary, Ink::Text3, "IV"),
                    ui::line(look, Role::MonoSm, Ink::Text, iv.clone())
                ]
                .spacing(ui::tokens::SP2),
                note(look, "Keep it. You need it to decrypt.")
            ]
            .spacing(ui::tokens::SP_H)
            .into()
        }),
        _ => None,
    }
}

fn main<'a>(
    app: &'a App,
    look: &Look,
    chosen: &'static Algorithm,
    width: f32,
    room: Room,
) -> Element<'a, Msg> {
    let state = app.tools.for_page(ToolPage::Encrypt);
    let decrypt = app.tools.crypto_decrypt;
    let columns = width >= IO_COLUMNS_FROM;
    let tall = setup_height(app, chosen.kind).max(room.height);
    let height = if columns {
        (tall - 90.0).max(220.0)
    } else {
        ((tall - 130.0) / 2.0).max(170.0)
    };
    let on_input = decrypt && !chosen.kind.one_way();
    let show_format = !chosen.kind.no_format();
    let input_tools = if on_input && show_format {
        vec![format_choice(app, look)]
    } else {
        Vec::new()
    };
    let mut output_tools = if !on_input && show_format {
        vec![format_choice(app, look)]
    } else {
        Vec::new()
    };
    output_tools.push(
        ui::btn(look, Kind::Default, "Copy")
            .icon(ui::icons::COPY)
            .on_press(msg(ToolsMsg::CopyOutput))
            .into(),
    );
    output_tools.push(
        ui::btn(look, Kind::Default, "Swap")
            .icon(ui::icons::SWAP)
            .on_press(msg(ToolsMsg::SwapOutput))
            .into(),
    );
    let placeholder = if decrypt {
        "Paste the text to decrypt"
    } else {
        "Type or paste text"
    };
    let head = |title, tools| {
        container(heading(look, title, tools))
            .height(Length::Fixed(ui::tokens::H_LG))
            .align_y(iced::alignment::Vertical::Center)
    };
    let input = column![
        head("Input", input_tools),
        ui::area(
            look,
            &state.left,
            placeholder,
            |action| msg(ToolsMsg::Left(action)),
            height,
            Ground::Well,
        )
    ]
    .spacing(ui::tokens::SP1);
    let mut output = column![
        head("Output", output_tools),
        ui::area(
            look,
            &app.tools.crypto_output,
            "",
            |action| msg(ToolsMsg::CryptoOutput(action)),
            height,
            Ground::Well,
        )
    ]
    .spacing(ui::tokens::SP1);
    if let Some(status) = status(app, look) {
        output = output.push(status);
    }
    if columns {
        row![
            container(input).width(Length::Fill),
            container(output).width(Length::Fill)
        ]
        .spacing(ui::tokens::SP4)
        .into()
    } else {
        column![input, output].spacing(ui::tokens::SP4).into()
    }
}
