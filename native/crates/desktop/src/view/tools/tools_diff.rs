//! The text diff: two boxes, a count, and one column of numbered lines.

use super::tools_parts::{heading, msg, note, pair, two_fit};
use super::Room;
use crate::app::{tools::ToolPage, tools::ToolResult, tools::ToolsMsg, App, Msg};
use crate::ui::{self, Ground, Ink, Kind, Look, Role, Tint};
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};

const AREA_HEIGHT: f32 = 180.0;
const OUTPUT_HEIGHT: f32 = 480.0;
const ROW_HEIGHT: f32 = 18.0;
/// Rows drawn; more would slow every keystroke.
const MAX_ROWS: usize = 1500;

pub(super) fn actions<'a>(app: &App, look: &Look) -> Vec<Element<'a, Msg>> {
    let state = app.tools.for_page(ToolPage::Diff);
    let (spaces, case) = (state.diff_ignore_whitespace, state.diff_ignore_case);
    vec![
        ui::btn(look, Kind::Default, "Ignore whitespace")
            .pressed(spaces)
            .on_press(msg(ToolsMsg::DiffIgnoreWhitespace(!spaces)))
            .into(),
        ui::btn(look, Kind::Default, "Ignore case")
            .pressed(case)
            .on_press(msg(ToolsMsg::DiffIgnoreCase(!case)))
            .into(),
        ui::btn(look, Kind::Default, "Swap")
            .on_press(msg(ToolsMsg::DiffSwap))
            .into(),
        ui::btn(look, Kind::Default, "Copy diff")
            .on_press(msg(ToolsMsg::DiffCopy))
            .into(),
        ui::btn(look, Kind::Ghost, "Clear")
            .on_press(msg(ToolsMsg::DiffClear))
            .into(),
    ]
}

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let state = app.tools.for_page(ToolPage::Diff);
    let left = column![
        heading(look, "Left", Vec::new()),
        ui::area(
            look,
            &state.left,
            "Left text",
            |action| msg(ToolsMsg::Left(action)),
            AREA_HEIGHT,
            Ground::Well,
        )
    ]
    .spacing(ui::tokens::SP2);
    let right = column![
        heading(look, "Right", Vec::new()),
        ui::area(
            look,
            &state.right,
            "Right text",
            |action| msg(ToolsMsg::Right(action)),
            AREA_HEIGHT,
            Ground::Well,
        )
    ]
    .spacing(ui::tokens::SP2);
    let mut page =
        column![pair(two_fit(room.width), left.into(), right.into())].spacing(ui::tokens::SP3);
    let blank = state.left.is_empty() && state.right.is_empty();
    match &state.result {
        _ if blank => page = page.push(note(look, "Paste text on both sides to compare it.")),
        ToolResult::Diff(Ok(diff)) => {
            let counts = if diff.added == 0 && diff.removed == 0 {
                "The two texts are the same.".into()
            } else {
                format!(
                    "+{} added, -{} removed, {} unchanged",
                    diff.added, diff.removed, diff.unchanged
                )
            };
            page = page.push(note(look, counts)).push(lines(look, diff));
        }
        ToolResult::Diff(Err(why)) => page = page.push(note(look, why.clone())),
        _ => {}
    }
    page.into()
}

fn number<'a>(look: &Look, value: Option<usize>) -> Element<'a, Msg> {
    let words = value.map_or_else(String::new, |value| value.to_string());
    container(ui::line(look, Role::MonoSm, Ink::Text3, words))
        .width(Length::Fixed(44.0))
        .align_right(Length::Fixed(44.0))
        .into()
}

fn lines<'a>(look: &Look, diff: &crate::app::tools::DiffSummary) -> Element<'a, Msg> {
    let unified = diff.unified();
    let mut rows = column![];
    for entry in unified.iter().take(MAX_ROWS) {
        let tint = match entry.mark() {
            '+' => Tint::Good,
            '-' => Tint::Bad,
            _ => Tint::Plain,
        };
        let text = ui::mono_block(look, Ink::Text, entry.text.to_owned());
        let line = row![
            number(look, entry.left),
            number(look, entry.right),
            container(ui::line(
                look,
                Role::MonoSm,
                Ink::Text2,
                entry.mark().to_string()
            ))
            .width(Length::Fixed(16.0)),
            text
        ]
        .spacing(ui::tokens::SP1);
        rows = rows.push(ui::band(look, tint, line));
    }
    if unified.len() > MAX_ROWS {
        rows = rows.push(
            container(note(look, "Only the first 1500 lines are drawn.")).padding(ui::tokens::SP3),
        );
    }
    let tall = unified.len().min(MAX_ROWS) as f32 * ROW_HEIGHT;
    let body: Element<'a, Msg> = if tall > OUTPUT_HEIGHT {
        container(ui::scroll(look, rows))
            .height(Length::Fixed(OUTPUT_HEIGHT))
            .into()
    } else {
        rows.into()
    };
    ui::well_card(look, body, ui::tokens::R_CONTROL)
        .padding(Padding::from([ui::tokens::SP2, 0.0]))
        .into()
}
