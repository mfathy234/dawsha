//! An edit's change under its tool row: numbered lines, folded when long, and the way to the file.

use super::{msg, Draw};
use crate::app::chat_view::ChatViewMsg;
use crate::app::turns::TurnMsg;
use crate::app::Msg;
use crate::turn_cards::RowKind;
use crate::ui::{self, chat_rows};
use crate::view::chat_turns::marked_line;
use dawsha_chat::diff::{DiffLine, LineKind, ToolDiff};
use dawsha_chat::ToolCall;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

/// A change longer than this, and a few more, folds to it until it is opened.
const FOLD: usize = 24;
const HEIGHT: f32 = 420.0;

pub(super) fn change(draw: &Draw<'_>, call: &ToolCall, diff: &ToolDiff) -> Element<'static, Msg> {
    let look = &draw.look;
    let key = format!("diff:{}", call.id);
    let folds = diff.lines.len() > FOLD + 4;
    let open = draw.app.chat.view.open.contains(&key);
    let shown = if folds && !open {
        FOLD
    } else {
        diff.lines.len()
    };
    let lines = container(lines(draw, diff, shown))
        .width(Length::Fill)
        .padding([ui::tokens::SP1, 0.0]);
    let mut body = column![ui::scroll_fit(look, lines, HEIGHT)];
    if let Some(foot) = foot(draw, call, diff, key, (folds, open, shown)) {
        body = body.push(foot);
    }
    ui::inset(look, ui::InsetFill::Surface, body)
        .width(Length::Fill)
        .into()
}

fn lines(draw: &Draw<'_>, diff: &ToolDiff, shown: usize) -> Element<'static, Msg> {
    let digits = diff
        .lines
        .iter()
        .filter_map(|line| line.number)
        .max()
        .map_or(3, |number| number.to_string().len().max(3));
    let mut lines = Column::new();
    for line in diff.lines.iter().take(shown) {
        lines = lines.push(painted(draw, line, digits));
    }
    lines.into()
}

fn painted(draw: &Draw<'_>, line: &DiffLine, digits: usize) -> Element<'static, Msg> {
    let kind = match line.kind {
        LineKind::Add => RowKind::Add,
        LineKind::Del => RowKind::Del,
        LineKind::Context => RowKind::Context,
        LineKind::Gap => return marked_line(&draw.look, RowKind::Hunk, &[], "⋯".into()),
    };
    let number = line.number.map_or_else(String::new, |n| n.to_string());
    let number = format!("{number:>digits$}");
    marked_line(&draw.look, kind, &[number], line.text.clone())
}

/// "Show 12 more lines", what was left out, and "Open in Files".
fn foot(
    draw: &Draw<'_>,
    call: &ToolCall,
    diff: &ToolDiff,
    key: String,
    (folds, open, shown): (bool, bool, usize),
) -> Option<Element<'static, Msg>> {
    let look = &draw.look;
    let mut left = Column::new().spacing(ui::tokens::SP1);
    let mut any = false;
    if folds {
        let label = if open {
            "Show less".to_string()
        } else {
            let hidden = diff.lines.len() - shown + diff.more;
            let lines = if hidden == 1 { "line" } else { "lines" };
            format!("Show {hidden} more {lines}")
        };
        let toggle = msg(ChatViewMsg::Toggle(key));
        left = left.push(chat_rows::text_link(look, label, toggle));
        any = true;
    }
    if diff.more > 0 && (open || !folds) {
        let words = format!("{} more changed lines not shown", diff.more);
        left = left.push(ui::t(look, ui::Role::Caption, words));
        any = true;
    }
    let mut foot = row![left, Space::new().width(Length::Fill)];
    let file = draw.folder.clone().zip(call.path.clone());
    let local = |path: &str| dawsha_core::local_path::is_local(std::path::Path::new(path));
    if let Some((folder, path)) = file.filter(|(_, path)| local(path)) {
        let open = Msg::Turn(TurnMsg::OpenFile(folder, path));
        foot = foot.push(chat_rows::text_link(look, "Open in Files".into(), open));
        any = true;
    }
    any.then(|| {
        container(foot.align_y(iced::Alignment::End))
            .padding([ui::tokens::SP1, ui::tokens::SP3])
            .into()
    })
}
