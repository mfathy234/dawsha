//! The Chat view: the active agent's thread, slash suggestions and the composer.

use super::chat_thread;
use crate::app::saved_prompts::SavedMsg;
use crate::app::{composer_id, App, Msg};
use crate::chat::{fuzzy_score, suggestions};
use crate::saved_prompts::{one_line, text_to_save};
use crate::theme::Palette;
use crate::ui::{self, chat_rows, icons, IconSize, Kind, Look, Role, Tone};
use iced::alignment::Alignment;
use iced::widget::{column, container, responsive, row, Column, Row, Space};
use iced::{Element, Length, Size};

/// How many slash-command suggestions the list shows.
const SUGGESTION_ROWS: usize = 8;
const LARGE_WIDTH: f32 = 900.0;
const LARGE_HEIGHT: f32 = 560.0;

/// The whole Chat view, in place of the pane grid.
pub(super) fn chat_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body =
        column![chat_rows::column_beside_bar(agent_bar(app, &look))].spacing(ui::tokens::SP3);
    if let Some(error) = &app.chat.error {
        let error = ui::callout(&look, ui::Severity::Error, error.clone(), None);
        body = body.push(chat_rows::column_beside_bar(error));
    }
    body = body
        .push(chat_thread::thread(app, &look))
        .push(chat_rows::column_beside_bar(suggestion_list(app, &look)))
        .push(chat_rows::column_beside_bar(composer(app, &look)));
    container(body)
        .padding([ui::tokens::SP5, 0.0])
        .height(Length::Fill)
        .into()
}

/// The large picture over the whole window, while one is open.
pub(super) fn lightbox(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if app.layout != crate::app::Layout::Chat {
        return None;
    }
    let lightbox = app.chat.lightbox?;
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
