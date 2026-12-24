//! The dev converter: timestamps, cron schedules and encodings.

use super::tools_parts::{error_line, msg, note, pair, two_fit};
use super::Room;
use crate::app::{
    tools::ConverterResult, tools::ToolPage, tools::ToolResult, tools::ToolsMsg, App, Msg,
};
use crate::ui::{self, ChoiceStyle, Ground, Ink, Kind, Look, Role, Tint};
use dawsha_devtools::{CronDescription, Encoding, Timestamp};
use iced::widget::{column, container, row};
use iced::{Element, Length};

/// The narrowest a card may be before the columns drop to one.
const TRACK: f32 = 420.0;
const AREA_HEIGHT: f32 = 120.0;

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let empty = ConverterResult::default();
    let answer = match &app.tools.for_page(ToolPage::Converter).result {
        ToolResult::Converter(answer) => answer,
        _ => &empty,
    };
    let time = timestamps(app, look, answer);
    let cron = cron(app, look, answer);
    let encoding = encoding(app, look, answer, room);
    // Three tracks leave the third empty, so two cards then keep a third of the width each.
    let tracks = ((room.width + ui::tokens::SP3) / (TRACK + ui::tokens::SP3)).floor() as usize;
    let top: Element<'a, Msg> = match tracks {
        0 | 1 => column![time, cron].spacing(ui::tokens::SP3).into(),
        2 => row![
            container(time).width(Length::Fill),
            container(cron).width(Length::Fill)
        ]
        .spacing(ui::tokens::SP3)
        .into(),
        _ => row![
            container(time).width(Length::Fill),
            container(cron).width(Length::Fill),
            iced::widget::Space::new().width(Length::Fill)
        ]
        .spacing(ui::tokens::SP3)
        .into(),
    };
    column![top, encoding].spacing(ui::tokens::SP3).into()
}

fn card<'a>(look: &Look, title: &'a str, body: iced::widget::Column<'a, Msg>) -> Element<'a, Msg> {
    ui::surface_card(
        look,
        column![ui::t(look, Role::CardTitle, title), body].spacing(ui::tokens::SP2),
        ui::tokens::R_TILE,
    )
    .into()
}

fn values<'a>(look: &Look, time: &Timestamp) -> Element<'a, Msg> {
    let rows = [
        ("ISO 8601", time.iso.clone()),
        ("UTC", time.utc.clone()),
        ("Local", time.local.clone()),
        ("Relative", time.relative.clone()),
        ("Unix seconds", time.seconds.to_string()),
        ("Unix ms", time.ms.to_string()),
    ];
    let mut list = column![].spacing(ui::tokens::SP_H);
    for (name, value) in rows {
        list = list.push(
            row![
                container(ui::line(look, Role::Secondary, Ink::Text3, name))
                    .width(Length::Fixed(92.0)),
                ui::btn(look, Kind::Ghost, value.clone())
                    .size(ui::Size::Sm)
                    .on_press(msg(ToolsMsg::CopyValue(name, value))),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        );
    }
    list.into()
}

fn timestamps<'a>(app: &'a App, look: &Look, answer: &ConverterResult) -> Element<'a, Msg> {
    let typed = app
        .tools
        .for_page(ToolPage::Converter)
        .converter_timestamp
        .clone();
    let input = row![
        ui::field(
            look,
            "Unix seconds, milliseconds or a date, or \"now\"",
            typed.clone()
        )
        .mono()
        .height(34.0)
        .on_input(|value| msg(ToolsMsg::ConverterTimestamp(value))),
        ui::btn(look, Kind::Default, "Now").on_press(msg(ToolsMsg::ConverterNow)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut body = column![input].spacing(ui::tokens::SP2);
    match &answer.timestamp {
        Some(Ok(time)) if !typed.trim().is_empty() => body = body.push(values(look, time)),
        Some(Err(why)) if !typed.trim().is_empty() => {
            body = body.push(error_line(look, why.clone()));
        }
        _ => {}
    }
    card(look, "Timestamps", body)
}

fn runs<'a>(look: &Look, found: &CronDescription) -> Element<'a, Msg> {
    let mut list = column![].spacing(ui::tokens::SP1);
    for (index, run) in found.runs_ms.iter().enumerate() {
        let Some(date) = chrono::DateTime::from_timestamp_millis(*run) else {
            continue;
        };
        list = list.push(
            row![
                ui::line(look, Role::Secondary, Ink::Text3, format!("{}.", index + 1)),
                ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text,
                    dawsha_devtools::local_text(&date.with_timezone(&chrono::Local))
                ),
                ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
                ),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    list.into()
}

fn cron<'a>(app: &'a App, look: &Look, answer: &ConverterResult) -> Element<'a, Msg> {
    let typed = app
        .tools
        .for_page(ToolPage::Converter)
        .converter_cron
        .clone();
    let input = ui::field(
        look,
        "min hour day month weekday, for example */15 9-17 * * 1-5",
        typed.clone(),
    )
    .mono()
    .height(34.0)
    .on_input(|value| msg(ToolsMsg::ConverterCron(value)));
    let mut body = column![input].spacing(ui::tokens::SP2);
    match &answer.cron {
        Some(Ok(found)) if !typed.trim().is_empty() => {
            body = body
                .push(ui::pill(look, Tint::Good, found.description.clone(), false))
                .push(runs(look, found));
        }
        Some(Err(why)) if !typed.trim().is_empty() => {
            body = body.push(error_line(look, why.clone()));
        }
        _ => {}
    }
    body = body.push(note(
        look,
        "Five fields, evaluated in UTC. Local time is shown beside each run.",
    ));
    card(look, "Cron expression", body)
}

fn encoding<'a>(
    app: &'a App,
    look: &Look,
    answer: &ConverterResult,
    room: Room,
) -> Element<'a, Msg> {
    let state = app.tools.for_page(ToolPage::Converter);
    let modes = [
        ("Base64", Encoding::Base64),
        ("Base64URL", Encoding::Base64Url),
        ("URL", Encoding::Url),
        ("Hex", Encoding::Hex),
    ];
    let format = ui::choice(
        look,
        ChoiceStyle::Soft,
        modes
            .into_iter()
            .map(|(label, mode)| {
                (
                    label,
                    state.converter_mode == mode,
                    msg(ToolsMsg::ConverterMode(mode)),
                )
            })
            .collect(),
    );
    let direction = ui::choice(
        look,
        ChoiceStyle::Soft,
        vec![
            (
                "Encode",
                !state.converter_decode,
                msg(ToolsMsg::ConverterDirection(false)),
            ),
            (
                "Decode",
                state.converter_decode,
                msg(ToolsMsg::ConverterDirection(true)),
            ),
        ],
    );
    let controls = row![
        format,
        direction,
        ui::btn(look, Kind::Default, "Use result as input")
            .on_press(msg(ToolsMsg::ConverterUseResult)),
        ui::btn(look, Kind::Default, "Copy result").on_press(msg(ToolsMsg::ConverterCopyResult)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .wrap();
    let input = ui::area(
        look,
        &state.converter_encoding,
        "Text to encode or decode",
        |action| msg(ToolsMsg::ConverterEncoding(action)),
        AREA_HEIGHT,
        Ground::Well,
    );
    let output = ui::area(
        look,
        &app.tools.converter_output,
        "Result",
        |action| msg(ToolsMsg::ConverterOutput(action)),
        AREA_HEIGHT,
        Ground::Well,
    );
    let mut body =
        column![controls, pair(two_fit(room.width - 32.0), input, output)].spacing(ui::tokens::SP2);
    if let Some(Err(why)) = &answer.encoding {
        if !state.converter_encoding.is_empty() {
            body = body.push(error_line(look, why.clone()));
        }
    }
    card(look, "Encode and decode", body)
}
