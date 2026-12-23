//! Review comments on a diff's lines: the add button, the boxes under a line and the button that hands them over.

use super::diff::At;
use crate::app::chat_view::comments::{CommentMsg, Place};
use crate::app::chat_view::ChatViewMsg;
use crate::app::{App, Msg};
use crate::review_drafts::{self, DraftStatus, ReviewDraft};
use crate::turn_cards::{DiffRow, RowKind};
use crate::ui::{self, chat_rows, Ink, Look, Role};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

fn msg(message: CommentMsg) -> Msg {
    Msg::ChatView(ChatViewMsg::Comment(message))
}

/// The lines around a commented one, as they are kept with it.
fn snippet(rows: &[DiffRow], at: usize) -> Vec<String> {
    rows[at.saturating_sub(1)..rows.len().min(at + 2)]
        .iter()
        .filter(|row| row.kind != RowKind::Hunk)
        .map(|row| {
            let sign = if row.kind == RowKind::Add { '+' } else { ' ' };
            format!("{sign} {}", row.text)
        })
        .collect()
}

/// A diff line with its "+" while the pointer is on it, and the comments saved on it.
pub(super) fn line(
    app: &App,
    look: &Look,
    at: &At<'_>,
    rows: &[DiffRow],
    index: usize,
    drawn: Element<'static, Msg>,
) -> Element<'static, Msg> {
    let item = &rows[index];
    let number = item.new.and_then(|number| usize::try_from(number).ok());
    let Some(number) = number.filter(|_| item.kind != RowKind::Del) else {
        return drawn;
    };
    let place = Place {
        folder: at.folder.to_string(),
        path: at.relative.clone(),
        line: number,
        text: item.text.clone(),
        snippet: snippet(rows, index),
    };
    let add = ui::icon_btn(
        look,
        ui::icons::PLUS,
        "Add a review comment on this line",
        ui::IconSize::Sm,
        false,
        Some(msg(CommentMsg::Add(place))),
    );
    let over = iced::widget::container(add).align_right(Length::Fill);
    let mut body = column![iced::widget::hover(drawn, over)];
    let hash = review_drafts::line_hash(&item.text);
    let open = app.chat.view.comment.as_ref();
    let here = |draft: &ReviewDraft| {
        draft.folder == at.folder
            && draft.path == at.relative
            && draft.line == number
            && (draft.hash.is_empty() || draft.hash == hash)
    };
    let saved = app.settings.review_drafts.iter().filter(|draft| {
        here(draft)
            && draft.status != DraftStatus::Dismissed
            && open.is_none_or(|open| open.id != draft.id)
    });
    for draft in saved {
        body = body.push(comment(look, draft));
    }
    if let Some(draft) = open.filter(|draft| here(draft)) {
        body = body.push(editor(look, draft));
    }
    body.into()
}

fn editor(look: &Look, draft: &ReviewDraft) -> Element<'static, Msg> {
    let field = ui::field(
        look,
        format!("Comment on line {}", draft.line),
        draft.text.clone(),
    )
    .on_input(|text| msg(CommentMsg::Text(text)))
    .on_submit(msg(CommentMsg::Save));
    let actions = row![
        chat_rows::text_link(look, "Save comment".into(), msg(CommentMsg::Save)),
        chat_rows::text_link(look, "Cancel".into(), msg(CommentMsg::Cancel)),
    ]
    .spacing(ui::tokens::SP3);
    let body = column![field, actions].spacing(ui::tokens::SP1);
    chat_rows::thread_block(look, ui::on_escape(body, msg(CommentMsg::Cancel)))
}

fn comment(look: &Look, draft: &ReviewDraft) -> Element<'static, Msg> {
    let words = ui::isolate(&draft.text);
    let under: Element<'static, Msg> = if draft.status == DraftStatus::Sent {
        ui::line(look, Role::Secondary, Ink::Text3, "Sent").into()
    } else {
        row![
            chat_rows::text_link(look, "Edit".into(), msg(CommentMsg::Edit(draft.id.clone()))),
            chat_rows::text_link(
                look,
                "Delete".into(),
                msg(CommentMsg::Delete(draft.id.clone()))
            ),
        ]
        .spacing(ui::tokens::SP3)
        .into()
    };
    let body: Column<'static, Msg> =
        column![ui::t(look, Role::Body, words), under].spacing(ui::tokens::SP1);
    chat_rows::thread_block(look, body)
}

/// "Send 2 comments to Claude Code", once the folder has comments that were not sent.
pub(super) fn send_button(app: &App, look: &Look, folder: &str) -> Option<Element<'static, Msg>> {
    let count = review_drafts::sendable(&app.settings.review_drafts, folder).len();
    let kind = app.chat.active_kind()?;
    let plural = if count == 1 { "" } else { "s" };
    let label = format!("Send {count} comment{plural} to {}", kind.label());
    let send = msg(CommentMsg::Send(folder.to_string()));
    let button = ui::btn(look, ui::Kind::Primary, label).size(ui::Size::Sm);
    (count > 0).then(|| button.on_press(send).into())
}
