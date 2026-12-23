//! The Diff tab: the shown response against the one pinned as its baseline.

use super::{format_bytes, format_ms, scroll};
use crate::app::http::diff::{DiffRow, DiffView, HeaderChange};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, http_kit::Hue, Ink, Look, Role};
use dawsha_editor::LineChange;
use iced::widget::{column, container, responsive, row, text::Wrapping, Space};
use iced::{Element, Length, Padding};

fn signed(value: f64, unit: &str) -> String {
    let sign = match value {
        v if v > 0.0 => "+",
        v if v < 0.0 => "-",
        _ => "±",
    };
    format!("{sign}{:.0} {unit}", value.abs())
}

fn stat<'a>(look: &Look, label: &'static str, value: String, changed: bool) -> Element<'a, Msg> {
    let ink = if changed { Ink::Danger } else { Ink::Text };
    // A number and its unit stay on one line when the column is narrow.
    let value = value.replace(" ms", "\u{a0}ms").replace(" B)", "\u{a0}B)");
    row![
        container(ui::line(look, Role::Secondary, Ink::Text3, label)).width(Length::Fixed(64.0)),
        ui::tc(look, Role::MonoSm, ink, value)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn summary<'a>(look: &Look, diff: &DiffView) -> Element<'a, Msg> {
    let (before, after) = diff.status;
    let status = if before == after {
        after.to_string()
    } else {
        format!("{before} → {after}")
    };
    let body = match (diff.comparable, diff.added + diff.removed) {
        (false, _) => "not compared".to_owned(),
        (true, 0) => "unchanged".to_owned(),
        (true, _) => format!("+{} -{}", diff.added, diff.removed),
    };
    let headers = if diff.headers.is_empty() {
        "unchanged".to_owned()
    } else {
        format!("{} changed", diff.headers.len())
    };
    #[allow(clippy::cast_precision_loss)]
    let grown = diff.sizes.1 as f64 - diff.sizes.0 as f64;
    column![
        stat(look, "Status", status, before != after),
        stat(
            look,
            "Time",
            format!(
                "{} ({})",
                format_ms(diff.times.1),
                signed(diff.times.1 - diff.times.0, "ms")
            ),
            false
        ),
        stat(
            look,
            "Size",
            format!("{} ({})", format_bytes(diff.sizes.1), signed(grown, "B")),
            false
        ),
        stat(look, "Headers", headers, !diff.headers.is_empty()),
        stat(look, "Body", body, diff.added + diff.removed > 0),
    ]
    .spacing(ui::tokens::SP1)
    .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP3]))
    .into()
}

fn header_row<'a>(look: &Look, ink: Ink, cells: [String; 3]) -> Element<'a, Msg> {
    let cell = |text: String| {
        ui::tc(look, Role::MonoSm, ink, text)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::FillPortion(1))
    };
    let [name, before, after] = cells;
    http_kit::ruled(
        look,
        container(row![cell(name), cell(before), cell(after)].spacing(ui::tokens::SP2))
            .padding(Padding::from([4.0, ui::tokens::SP3])),
    )
}

/// Narrower than this and a changed header is stacked: its name, then baseline → now.
const STACK_BELOW: f32 = 360.0;

fn header_stacked<'a>(look: &Look, name: String, values: String) -> Element<'a, Msg> {
    let line = |ink: Ink, words: String| {
        ui::tc(look, Role::MonoSm, ink, words)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
    };
    http_kit::ruled(
        look,
        container(column![line(Ink::Text3, name), line(Ink::Text, values)])
            .padding(Padding::from([4.0, ui::tokens::SP3])),
    )
}

pub(super) fn diff<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |room| page(state, &look, room.width < STACK_BELOW)).into()
}

fn page<'a>(state: &'a HttpState, look: &Look, narrow: bool) -> Element<'a, Msg> {
    let Some(diff) = state.diff.view.as_ref() else {
        return Space::new().into();
    };
    let mut content = column![summary(look, diff)];
    if !diff.headers.is_empty() {
        let none = || "—".to_owned();
        let values = |change: &HeaderChange| {
            (
                change.before.clone().unwrap_or_else(none),
                change.after.clone().unwrap_or_else(none),
            )
        };
        content = content.push(if narrow {
            header_stacked(look, "Header".to_owned(), "Baseline → Now".to_owned())
        } else {
            header_row(
                look,
                Ink::Text3,
                ["Header".into(), "Baseline".into(), "Now".into()],
            )
        });
        for change in &diff.headers {
            let (before, after) = values(change);
            content = content.push(if narrow {
                header_stacked(look, change.name.clone(), format!("{before} → {after}"))
            } else {
                header_row(look, Ink::Text, [change.name.clone(), before, after])
            });
        }
    }
    // Two controls that wrap, so neither label is cut in a narrow panel.
    let mode = |words: &str, all: bool| {
        http_kit::chips(
            look,
            vec![(
                words.to_owned(),
                state.diff.all == all,
                Msg::Http(HttpMsg::DiffAll(all)),
            )],
        )
    };
    let modes = row![mode("Changes only", false), mode("Show unchanged", true)]
        .spacing(ui::tokens::SP1)
        .wrap();
    content = content.push(
        column![
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "Body, compared with the pinned baseline"
            )
            .wrapping(Wrapping::Word),
            modes
        ]
        .spacing(ui::tokens::SP1)
        .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3])),
    );
    let note = |text: &'static str| {
        container(ui::tc(look, Role::Secondary, Ink::Text3, text))
            .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]))
    };
    if !diff.comparable {
        content = content.push(note(
            "A body was saved to a file because it is over the body cap, so it is not compared.",
        ));
    } else {
        if diff.truncated {
            content = content.push(note("Only the first 4000 lines of each body are compared."));
        }
        if diff.added + diff.removed == 0 && !state.diff.all {
            content = content.push(note("The body is the same as the baseline."));
        } else {
            content = content.push(body_rows(look, diff));
        }
    }
    scroll(look, content)
}

/// The compared lines.
pub(in crate::view) fn body_rows<'a>(look: &Look, diff: &DiffView) -> Element<'a, Msg> {
    let mut rows = column![];
    for line in &diff.rows {
        rows = rows.push(match line {
            DiffRow::Gap => http_kit::diff_line(look, None, "…".to_owned()),
            DiffRow::Line(LineChange::Same, text) => {
                http_kit::diff_line(look, None, format!("\u{200E}  {text}"))
            }
            DiffRow::Line(LineChange::Removed, text) => {
                http_kit::diff_line(look, Some(Hue::Red), format!("\u{200E}- {text}"))
            }
            DiffRow::Line(_, text) => {
                http_kit::diff_line(look, Some(Hue::Green), format!("\u{200E}+ {text}"))
            }
        });
    }
    rows.into()
}
