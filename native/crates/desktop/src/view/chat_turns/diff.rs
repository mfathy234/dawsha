//! A file's change under a reply card, line by line, with its review comments.

use super::{comments, diff_note, link};
use crate::app::turns::TurnMsg;
use crate::app::{App, Msg};
use crate::turn_cards::{DiffRow, RowKind, DIFF_FOLD};
use crate::turns_state::{CardKey, Diff};
use crate::ui::{self, Ink, Look, Role};
use iced::alignment::Alignment;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// The file a diff is of: as the card names it, within the checkout, and the checkout.
pub(super) struct At<'a> {
    pub path: &'a str,
    pub relative: String,
    pub folder: &'a str,
}

pub(super) fn view(
    app: &App,
    look: &Look,
    key: &CardKey,
    at: &At<'_>,
    diff: Option<&Diff>,
) -> Element<'static, Msg> {
    let (path, folder) = (at.path, at.folder);
    let (rows, changed_since, all) = match diff {
        Some(Diff::Ready {
            rows,
            changed_since,
            open,
        }) => (rows, *changed_since, *open),
        Some(Diff::Failed(error)) => {
            let words = ui::tc(look, Role::Secondary, Ink::Text2, error.clone());
            return diff_note(look, words);
        }
        _ => return diff_note(look, ui::empty_line(look, "Reading the change…")),
    };
    let shown = if all {
        rows.len()
    } else {
        rows.len().min(DIFF_FOLD)
    };
    let body = column![
        container(lines(app, look, at, rows, shown)).padding([ui::tokens::SP1, 0.0]),
        diff_foot(look, key, path, (rows, shown, changed_since), folder),
    ];
    ui::inset(look, ui::InsetFill::Well, body)
        .width(Length::Fill)
        .into()
}

fn lines(
    app: &App,
    look: &Look,
    at: &At<'_>,
    rows: &[DiffRow],
    shown: usize,
) -> Element<'static, Msg> {
    let digits = rows
        .iter()
        .flat_map(|row| [row.old, row.new])
        .flatten()
        .max()
        .map_or(2, |number| number.to_string().len().max(2));
    let mut lines = Column::new();
    for (index, item) in rows.iter().take(shown).enumerate() {
        let line = diff_line(look, item, digits);
        lines = lines.push(comments::line(app, look, at, rows, index, line));
    }
    if rows.is_empty() {
        return container(ui::empty_line(look, "No text changes to show."))
            .padding([ui::tokens::SP1, ui::tokens::SP3])
            .into();
    }
    lines.into()
}

fn diff_foot(
    look: &Look,
    key: &CardKey,
    path: &str,
    (rows, shown, changed_since): (&[DiffRow], usize, bool),
    folder: &str,
) -> Element<'static, Msg> {
    let count = |rows: &[DiffRow]| {
        rows.iter()
            .filter(|row| matches!(row.kind, RowKind::Add | RowKind::Del))
            .count()
    };
    let changes = count(rows);
    let visible = count(rows.get(..shown).unwrap_or(rows));
    let mut words = format!(
        "{visible} of {changes} change{}",
        if changes == 1 { "" } else { "s" }
    );
    if changed_since {
        words.push_str(" · changed since this reply");
    }
    let folded = shown < rows.len();
    let mut foot = row![container(ui::t(look, Role::Caption, words)).width(Length::Fill)]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center);
    if folded {
        foot = foot
            .push(link(
                look,
                "Show all",
                TurnMsg::DiffAll(key.clone(), path.to_string()),
            ))
            .push(link(look, "Open in Review", TurnMsg::Review(folder.into())));
    }
    foot = foot.push(link(
        look,
        "Open in Files",
        TurnMsg::OpenFile(folder.into(), path.into()),
    ));
    container(foot)
        .padding(iced::Padding {
            top: 2.0,
            right: ui::tokens::SP2,
            bottom: 2.0,
            left: ui::tokens::SP3,
        })
        .into()
}

fn diff_line(look: &Look, item: &DiffRow, digits: usize) -> Element<'static, Msg> {
    let number = |value: Option<u64>| {
        let value = value.map_or_else(String::new, |n| n.to_string());
        format!("{value:>digits$}")
    };
    let numbers = [number(item.old), number(item.new)];
    marked_line(look, item.kind, &numbers, item.text.clone())
}

/// One line of a change: its numbers, its mark and its words, tinted when it was added or removed.
pub(in crate::view) fn marked_line(
    look: &Look,
    kind: RowKind,
    numbers: &[String],
    text: String,
) -> Element<'static, Msg> {
    let words = |ink, text: String| ui::line(look, Role::MonoSm, ink, text);
    if kind == RowKind::Hunk {
        return ui::tint_row(None, words(Ink::Text3, text));
    }
    let (mark, sign, ink, color) = match kind {
        RowKind::Add => ("+", Ink::Done, Ink::Text, Some(look.p.done)),
        RowKind::Del => ("−", Ink::Danger, Ink::Text, Some(look.p.err)),
        _ => (" ", Ink::Text3, Ink::Text2, None),
    };
    let mut line = iced::widget::Row::new().spacing(ui::tokens::SP2);
    for number in numbers {
        line = line.push(words(Ink::Text3, number.clone()));
    }
    let line = line.push(words(sign, mark.to_string())).push(
        ui::tc(look, Role::MonoSm, ink, ui::ltr(&text))
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
    );
    ui::tint_row(color, line)
}
