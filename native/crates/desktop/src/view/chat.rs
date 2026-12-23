//! The Chat view: the active agent's thread, slash suggestions and the composer.

use super::chat_turns;
use crate::app::saved_prompts::SavedMsg;
use crate::app::{composer_id, App, Msg};
use crate::chat::{fuzzy_score, suggestions, Row as Row2, RowKind};
use crate::saved_prompts::{one_line, text_to_save};
use crate::theme::Palette;
use crate::turn_cards::TurnSummary;
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Tile, Tone};
use dawsha_core::ids::SessionId;
use iced::alignment::Alignment;
use iced::widget::{center_x, column, container, responsive, row, Column, Row, Space};
use iced::{Element, Length, Size};
use std::collections::HashMap;

/// How many slash-command suggestions the list shows.
const SUGGESTION_ROWS: usize = 8;
/// The widest the thread and composer grow.
const THREAD_WIDTH: f32 = 720.0;
const LARGE_WIDTH: f32 = 900.0;
const LARGE_HEIGHT: f32 = 560.0;

/// The whole Chat view, in place of the pane grid.
pub(super) fn chat_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![agent_bar(app, &look)]
        .spacing(ui::tokens::SP3)
        .max_width(THREAD_WIDTH);
    if let Some(error) = &app.chat.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    body = body
        .push(thread(app, &look))
        .push(suggestion_list(app, &look))
        .push(composer(app, &look));
    ui::page_fixed(container(body).center_x(Length::Fill))
}

/// The large picture over the whole window, while one is open.
pub(super) fn lightbox(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let lightbox = app.chat.lightbox?;
    if app.layout != crate::app::Layout::Chat {
        return None;
    }
    let handle =
        app.chat
            .image_handle(lightbox.session, lightbox.turn_index, lightbox.image_index)?;
    let image_count = app
        .chat
        .stretches
        .iter()
        .find(|stretch| stretch.session == lightbox.session)
        .and_then(|stretch| stretch.turns.get(lightbox.turn_index))
        .map_or(0, |turn| turn.image_data.len());
    let look = Look::new(p);
    Some(
        responsive(move |size| {
            ui::modal(
                &look,
                Space::new().width(Length::Fill).height(Length::Fill),
                large_picture(&look, lightbox, handle.clone(), image_count, size),
                Msg::ChatLightboxClose,
            )
        })
        .into(),
    )
}

fn large_picture<'a>(
    look: &Look,
    lightbox: crate::chat::ChatLightbox,
    handle: iced::widget::image::Handle,
    image_count: usize,
    window: Size,
) -> Element<'a, Msg> {
    let action = |label: &'static str, action| {
        ui::btn(look, Kind::Ghost, label).on_press(Msg::ChatImageAction(
            lightbox.session,
            lightbox.turn_index,
            lightbox.image_index,
            action,
        ))
    };
    let mut actions = Row::new().spacing(ui::tokens::SP2);
    if image_count > 1 {
        actions = actions
            .push(ui::btn(look, Kind::Ghost, "Previous").on_press(Msg::ChatLightboxStep(-1)))
            .push(ui::btn(look, Kind::Ghost, "Next").on_press(Msg::ChatLightboxStep(1)));
    }
    actions = actions
        .push(action("Copy image", crate::chat::ChatImageAction::Copy))
        .push(action(
            "Open externally",
            crate::chat::ChatImageAction::Open,
        ))
        .push(action(
            "Reveal in folder",
            crate::chat::ChatImageAction::Reveal,
        ))
        .push(ui::btn(look, Kind::Primary, "Close").on_press(Msg::ChatLightboxClose));
    let width = (window.width - ui::tokens::SP8 * 2.0).min(LARGE_WIDTH);
    let height = (window.height - ui::tokens::SP8 * 4.0).min(LARGE_HEIGHT);
    ui::dialog_card(
        look,
        width,
        column![ui::image_full_handle(handle, height), actions.wrap()].spacing(ui::tokens::SP3),
    )
}

fn agent_bar(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut bar = row![ui::t(look, Role::Secondary, "Chat with")]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    for pane in app.panes.iter().filter(|pane| pane.kind.agent().is_some()) {
        let session = pane.snapshot.session;
        let active = app.chat.active_session() == Some(session);
        let name = pane.name.clone();
        let message = (!active).then_some(Msg::ChatSwitch(session));
        bar = bar.push(
            ui::chip(
                look,
                if active { Tone::Accent } else { Tone::Neutral },
                name,
            )
            .on_press_maybe(message),
        );
    }
    if let Some(todo) = &app.chat.todo {
        bar = bar.push(ui::t(
            look,
            Role::Secondary,
            format!("To-dos {}/{} · {}", todo.done, todo.total, todo.current),
        ));
    }
    if app.chat.handover_file.is_some() {
        bar = bar.push(ui::btn(look, Kind::Ghost, "Reveal handover").on_press(Msg::RevealHandover));
    }
    bar.wrap().into()
}

fn thread<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let rows = app.chat.visible_rows();
    let folder = app
        .chat
        .active_session()
        .and_then(|session| {
            app.panes
                .iter()
                .find(|pane| pane.snapshot.session == session)
        })
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone());
    let mut lines = Column::new().spacing(ui::tokens::SP4).width(Length::Fill);
    if rows.is_empty() {
        lines = lines.push(ui::empty_line(look, empty_line(app)));
    }
    let cards = cards_by_row(app);
    let skipped = app.chat.row_count().saturating_sub(rows.len());
    if let Some(line) = super::rewind::tried_line(app, look) {
        lines = lines.push(line);
    }
    let turns = turns_by_row(app);
    let session = app.chat.active_session();
    let mark = app
        .turns
        .rewind
        .mark
        .as_ref()
        .filter(|mark| Some(mark.session) == session);
    // Everything from a rewound or edited message on is dimmed, until a newer message is sent.
    let dim_id = mark
        .map(|mark| mark.message.as_str())
        .or_else(|| app.turns.rewind.edit.as_ref().map(|e| e.message.as_str()));
    let dim_from = dim_id.and_then(|id| {
        turns
            .iter()
            .position(|turn| turn.is_some_and(|turn| turn.role == "user" && turn.id == id))
    });
    let newer = mark.zip(dim_from).is_some_and(|(_, from)| {
        turns
            .iter()
            .skip(from + 1)
            .flatten()
            .any(|turn| turn.role == "user" && turn.at > turns[from].and_then(|t| t.at))
    });
    let dim_from = dim_from.filter(|_| !newer);
    for (at, row) in rows.iter().enumerate() {
        let place = at + skipped;
        let turn = turns.get(place).copied().flatten();
        let dim = dim_from.is_some_and(|from| place >= from);
        let edit =
            app.turns.rewind.edit.as_ref().filter(|edit| {
                turn.is_some_and(|turn| turn.role == "user" && turn.id == edit.message)
            });
        if let Some(mark) = mark.filter(|_| dim_from == Some(place)) {
            lines = lines.push(super::rewind::mark_line(look, mark.at, mark.paths.len()));
        }
        lines = lines.push(match (&row.tool, row.kind, edit) {
            (Some(call), RowKind::Tool, _) => chat_turns::tool_row(app, look, call),
            (_, RowKind::User, Some(edit)) => super::rewind::edit_box(look, edit),
            (_, RowKind::User, None) => {
                let shown = row_view(row, look, folder.as_deref(), &app.file_link_cache, dim);
                match turn {
                    Some(turn) => ui::hover_actions(
                        shown,
                        super::rewind::actions(app, look, &turn.id, turn.at, &row.text),
                    ),
                    None => shown,
                }
            }
            _ => row_view(row, look, folder.as_deref(), &app.file_link_cache, dim),
        });
        if let Some((session, summary)) = cards.get(&(at + skipped)) {
            let folder = session_folder(app, *session).unwrap_or_default();
            let key = (*session, summary.key.clone());
            lines = lines.push(chat_turns::card(app, look, key, summary, &folder));
        }
    }
    ui::scroll_watched(look, lines, |viewport| {
        Msg::ChatScrolled(viewport.relative_offset().y)
    })
}

/// The turn behind each row of the whole thread; None for a divider.
fn turns_by_row(app: &App) -> Vec<Option<&dawsha_chat::Turn>> {
    let mut turns = Vec::new();
    for stretch in &app.chat.stretches {
        if stretch.divider.is_some() {
            turns.push(None);
        }
        turns.extend(stretch.turns.iter().map(Some));
    }
    turns
}

/// Each reply card by the place of its reply in the whole thread.
fn cards_by_row(app: &App) -> HashMap<usize, (SessionId, &TurnSummary)> {
    let mut cards = HashMap::new();
    let mut before = 0;
    for stretch in &app.chat.stretches {
        before += usize::from(stretch.divider.is_some());
        let list = app.turns.summaries.get(&(stretch.session, stretch.part));
        for summary in list.into_iter().flatten() {
            if summary.reply < stretch.turns.len() {
                cards.insert(before + summary.reply, (stretch.session, summary));
            }
        }
        before += stretch.turns.len();
    }
    cards
}

fn session_folder(app: &App, session: SessionId) -> Option<String> {
    app.panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
}

fn empty_line(app: &App) -> &'static str {
    if app.chat.active_session().is_some() {
        "Nothing in this chat yet. Send a message below."
    } else {
        "Start Claude Code, Codex or Antigravity to chat with it."
    }
}

fn row_view(
    row: &Row2,
    look: &Look,
    folder: Option<&str>,
    cache: &crate::file_links::LinkSegmentCache,
    dim: bool,
) -> Element<'static, Msg> {
    if row.kind == RowKind::Divider {
        return center_x(ui::t(look, Role::Caption, row.text.clone())).into();
    }
    let mine = row.kind == RowKind::User;
    let linked = super::chat_links::linked(look, folder, cache, &row.text);
    let text =
        |ink| linked.unwrap_or_else(|| ui::tc(look, Role::Body, ink, row.text.clone()).into());
    let message: Element<'static, Msg> = match row.kind {
        RowKind::User => {
            let ink = if dim { Ink::Text3 } else { Ink::Text };
            ui::tile(look, Tile::Raised, text(ink)).into()
        }
        RowKind::Tool => text(Ink::Text3),
        _ => text(if dim { Ink::Text3 } else { Ink::Text }),
    };
    let mut body = column![message].spacing(ui::tokens::SP2).align_x(if mine {
        Alignment::End
    } else {
        Alignment::Start
    });
    for error in &row.image_errors {
        let label = if error.contains("outside") || error.contains("Network") {
            "Image not shown: it is outside this project"
        } else {
            "Image not available"
        };
        body = body.push(ui::t(look, Role::Caption, label));
    }
    if !row.images.is_empty() {
        let mut images = Row::new()
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        let single = row.images.len() == 1;
        for (image_index, handle) in row.image_indices.iter().zip(&row.images) {
            if let (Some(session), Some(turn_index)) = (row.session, row.turn_index) {
                let picture = if single {
                    ui::image_in_thread(look, handle.clone())
                } else {
                    ui::image_thumbnail_handle(look, handle.clone())
                };
                images = images.push(ui::content_button(
                    look,
                    Kind::Ghost,
                    picture,
                    Msg::ChatLightboxOpen(session, turn_index, *image_index),
                ));
            }
        }
        body = body.push(images.wrap());
    }
    let body = container(body).width(Length::Fill);
    if mine {
        body.align_x(Alignment::End).into()
    } else {
        body.into()
    }
}

fn saved_rows(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let draft = &app.chat.draft;
    let query = draft
        .strip_prefix('/')
        .filter(|q| !q.contains(char::is_whitespace));
    let row = |label: String, message: SavedMsg| {
        ui::btn(look, Kind::Ghost, label)
            .fill()
            .on_press(Msg::Saved(message))
            .into()
    };
    let mut rows: Vec<Element<'static, Msg>> = app
        .settings
        .saved_prompts
        .iter()
        .filter(|p| query.is_some_and(|q| fuzzy_score(q, &p.name).is_some()))
        .take(SUGGESTION_ROWS)
        .map(|p| {
            let label = format!("{} · {}", p.name, one_line(&p.text));
            row(label, SavedMsg::Use(p.id.clone()))
        })
        .collect();
    let saving = text_to_save(draft).is_some_and(|text| !text.is_empty());
    if saving || query.is_some_and(|q| !q.is_empty() && "save".starts_with(q)) {
        let label = "/save · Save the rest of this message as a prompt".to_string();
        rows.push(row(label, SavedMsg::AskSave));
    }
    rows
}

fn suggestion_list(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP1);
    let saved = saved_rows(app, look);
    if !saved.is_empty() {
        list = list.push(ui::t(look, Role::Caption, "Saved")).extend(saved);
    }
    for command in suggestions(&app.chat.draft, &app.chat.commands)
        .into_iter()
        .take(SUGGESTION_ROWS)
    {
        let label = format!("/{} · {}", command.name, command.description);
        list = list.push(
            ui::btn(look, Kind::Ghost, label)
                .fill()
                .on_press(Msg::ChatPick(command.name)),
        );
    }
    list.into()
}

fn composer(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP2);
    for attachment in &app.chat.attachments {
        body = body.push(
            row![
                ui::image_thumbnail_handle(look, attachment.image.clone()),
                container(ui::t(look, Role::Secondary, attachment.path.clone()))
                    .width(Length::Fill),
                ui::icon_btn(
                    look,
                    icons::CLOSE,
                    "Remove image",
                    IconSize::Md,
                    false,
                    Some(Msg::ChatRemoveImage(attachment.path.clone()))
                ),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
        );
    }
    let hint = app.chat.active_kind().map_or_else(
        || "Type a message…".to_string(),
        |kind| format!("Message {}. Enter to send", kind.label()),
    );
    let input = ui::field(look, hint, app.chat.draft.clone())
        .id(composer_id())
        .on_input(Msg::ChatDraft)
        .on_paste(Msg::ChatPaste)
        .on_submit(Msg::ChatSend);
    let attach = ui::btn(look, Kind::Ghost, "Attach image")
        .on_press_maybe(app.chat.active_session().map(|_| Msg::ChatPickImage));
    let send = ui::btn(look, Kind::Primary, "Send")
        .on_press_maybe(app.chat.active_session().map(|_| Msg::ChatSend));
    body.push(input)
        .push(
            row![attach, Space::new().width(Length::Fill), send]
                .spacing(ui::tokens::SP2)
                .align_y(Alignment::Center),
        )
        .into()
}
