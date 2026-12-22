//! The JSON tools: two editors and the differences between their values.

use super::tools_parts::{error_line, heading, msg, note, pair};
use super::Room;
use crate::app::{
    tools::JsonToolResult, tools::ToolPage, tools::ToolResult, tools::ToolsMsg, App, Msg,
};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devtools::{JsonChange, JsonChangeKind, JsonDiff};
use iced::widget::{column, container, row, text_editor};
use iced::{Element, Length, Padding};

/// Below this pane width the two editors stack.
const COLUMNS_ABOVE: f32 = 1100.0;
const ROW_HEIGHT: f32 = 28.0;
const TABLE_HEIGHT: f32 = 360.0;
/// Rows drawn; more would slow every keystroke.
const MAX_ROWS: usize = 500;

pub(super) fn actions<'a>(look: &Look) -> Vec<Element<'a, Msg>> {
    vec![
        ui::btn(look, Kind::Default, "Format both")
            .on_press(msg(ToolsMsg::JsonRewrite(false)))
            .into(),
        ui::btn(look, Kind::Default, "Minify both")
            .on_press(msg(ToolsMsg::JsonRewrite(true)))
            .into(),
        ui::btn(look, Kind::Default, "Compare with last response")
            .on_press(msg(ToolsMsg::JsonLastResponse))
            .into(),
        ui::btn(look, Kind::Primary, "Compare")
            .on_press(msg(ToolsMsg::Operation("compare".into())))
            .into(),
    ]
}

struct Side<'a> {
    title: &'static str,
    placeholder: &'static str,
    content: &'a text_editor::Content,
    error: Option<&'a str>,
    checked: bool,
}

fn side<'a>(
    look: &Look,
    side: Side<'a>,
    size: (f32, f32),
    on_action: fn(text_editor::Action) -> ToolsMsg,
) -> Element<'a, Msg> {
    let mut trailing = Vec::new();
    if side.checked && side.error.is_none() && !side.content.is_empty() {
        let lines = side.content.text().trim_end().lines().count();
        trailing.push(
            ui::line(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("Valid · {lines} lines"),
            )
            .into(),
        );
    }
    let editor = ui::json_area(
        look,
        side.content,
        side.placeholder,
        move |action| msg(on_action(action)),
        size.0,
        size.1,
    );
    let mut part = column![heading(look, side.title, trailing), editor].spacing(ui::tokens::SP2);
    if let Some(error) = side.error {
        part = part.push(error_line(look, error));
    }
    part.into()
}

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let state = app.tools.for_page(ToolPage::Json);
    let columns = room.pane > COLUMNS_ABOVE;
    let width = if columns {
        (room.width - ui::tokens::SP3) / 2.0
    } else {
        room.width
    };
    // The released editor is the window height less 380, between 260 and 720.
    let height = (room.height - 202.0).clamp(260.0, 720.0);
    let checked = matches!(state.result, ToolResult::Json(_));
    let original = side(
        look,
        Side {
            title: "Original",
            placeholder: "Paste the original JSON",
            content: &state.left,
            error: state.json_errors[0].as_deref(),
            checked,
        },
        (width, height),
        ToolsMsg::Left,
    );
    let modified = side(
        look,
        Side {
            title: "Modified",
            placeholder: "Paste the modified JSON",
            content: &state.right,
            error: state.json_errors[1].as_deref(),
            checked,
        },
        (width, height),
        ToolsMsg::Right,
    );
    let diff = match &state.result {
        ToolResult::Json(Ok(JsonToolResult::Compared(diff)))
            if !state.left.is_empty() && !state.right.is_empty() =>
        {
            Some(diff)
        }
        _ => None,
    };
    let status = app.tools.json_status.clone().unwrap_or_else(|| {
        if state.left.is_empty() || state.right.is_empty() {
            "Paste two documents to compare them.".into()
        } else {
            diff.map_or_else(String::new, summary)
        }
    });
    let mut page = column![pair(columns, original, modified)].spacing(ui::tokens::SP3);
    if !status.is_empty() {
        page = page.push(note(look, status));
    }
    if let Some(diff) = diff.filter(|diff| !diff.changes.is_empty()) {
        page = page.push(table(look, diff, room.width));
    }
    page.into()
}

fn summary(diff: &JsonDiff) -> String {
    if diff.changes.is_empty() {
        return "The documents match.".into();
    }
    let parts: Vec<String> = [
        (JsonChangeKind::Changed, "changed"),
        (JsonChangeKind::Added, "added"),
        (JsonChangeKind::Removed, "removed"),
    ]
    .into_iter()
    .filter_map(|(kind, word)| {
        let count = diff
            .changes
            .iter()
            .filter(|change| change.kind == kind)
            .count();
        (count > 0).then(|| format!("{count} {word}"))
    })
    .collect();
    let mut sentence = parts.join(", ");
    if diff.truncated {
        sentence.push_str(". Only the first 5000 differences are shown.");
    }
    sentence
}

fn shown(value: Option<&serde_json::Value>) -> String {
    let Some(value) = value else {
        return "—".into();
    };
    let text = value.to_string();
    if text.chars().count() > 300 {
        format!("{}…", ui::fit_text(&text, 300).trim_end_matches('…'))
    } else {
        text
    }
}

fn cells<'a>(
    look: &Look,
    widths: [f32; 3],
    role: Role,
    values: [(String, Ink); 3],
) -> Element<'a, Msg> {
    let glyph = ui::text_width("0000000000", role, None) / 10.0;
    let mut line = row![]
        .spacing(ui::tokens::SP3)
        .height(Length::Fixed(ROW_HEIGHT));
    for (width, (value, ink)) in widths.into_iter().zip(values) {
        let room = (width / glyph.max(1.0)).floor().max(4.0) as usize;
        line = line.push(
            container(ui::line(look, role, ink, ui::fit_text(&value, room)))
                .width(Length::Fixed(width))
                .height(Length::Fill)
                .align_y(iced::alignment::Vertical::Center)
                .clip(true),
        );
    }
    container(line)
        .padding(Padding::from([0.0, ui::tokens::SP3]))
        .into()
}

fn table<'a>(look: &Look, diff: &JsonDiff, width: f32) -> Element<'a, Msg> {
    let free = width - 4.0 * ui::tokens::SP3;
    let widths = [free / 5.0, free * 2.0 / 5.0, free * 2.0 / 5.0];
    let head = cells(
        look,
        widths,
        Role::Secondary,
        [
            ("Path".into(), Ink::Text3),
            ("Original".into(), Ink::Text3),
            ("Modified".into(), Ink::Text3),
        ],
    );
    let row_of = |change: &JsonChange| {
        cells(
            look,
            widths,
            Role::MonoSm,
            [
                (change.path.clone(), Ink::Text),
                (shown(change.before.as_ref()), Ink::Danger),
                (shown(change.after.as_ref()), Ink::Accent),
            ],
        )
    };
    let mut rows = column![];
    for change in diff.changes.iter().take(MAX_ROWS) {
        rows = rows.push(row_of(change));
    }
    if diff.changes.len() > MAX_ROWS {
        rows = rows.push(
            container(note(look, "Only the first 500 rows are drawn.")).padding(ui::tokens::SP3),
        );
    }
    let listed = diff.changes.len().min(MAX_ROWS + 1) as f32;
    let body = container(ui::scroll(look, rows)).height(Length::Fixed(
        (listed * ROW_HEIGHT).min(TABLE_HEIGHT - ROW_HEIGHT),
    ));
    ui::well_card(look, column![head, body], ui::tokens::R_CARD).into()
}
