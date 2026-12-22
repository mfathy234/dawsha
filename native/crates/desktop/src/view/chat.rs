//! The Chat view: the active agent's thread, slash suggestions and the composer.

use crate::app::{composer_id, App, Msg};
use crate::chat::{suggestions, Row, RowKind};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tile, Tone};
use iced::alignment::Alignment;
use iced::widget::{center, column, row, Column};
use iced::{Element, Length};

/// How many slash-command suggestions the list shows.
const SUGGESTION_ROWS: usize = 8;

/// The whole Chat view, in place of the pane grid.
pub(super) fn chat_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![agent_bar(app, &look)].spacing(ui::tokens::SP3);
    if let Some(error) = &app.chat.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    body = body
        .push(thread(app, &look))
        .push(suggestion_list(app, &look))
        .push(composer(app, &look));
    ui::page(&look, body)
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
    bar.into()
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
    let mut lines = Column::new().spacing(ui::tokens::SP2).width(Length::Fill);
    if rows.is_empty() {
        lines = lines.push(ui::empty_line(look, empty_line(app)));
    }
    for row in &rows {
        lines = lines.push(row_view(row, look, folder.as_deref(), &app.file_link_cache));
    }
    ui::scroll(look, lines)
}

fn empty_line(app: &App) -> &'static str {
    if app.chat.active_session().is_some() {
        "Nothing in this chat yet. Send a message below."
    } else {
        "Start Claude Code, Codex or Antigravity to chat with it."
    }
}

fn row_view(
    row: &Row,
    look: &Look,
    folder: Option<&str>,
    cache: &std::collections::HashMap<
        (String, String),
        (std::time::Instant, Vec<crate::file_links::Segment>),
    >,
) -> Element<'static, Msg> {
    if row.kind == RowKind::Divider {
        return center(ui::t(look, Role::Caption, row.text.clone())).into();
    }
    let (tone, ink) = match row.kind {
        RowKind::User => (Tone::Accent, Ink::Text),
        RowKind::Tool => (Tone::Neutral, Ink::Text2),
        _ => (Tone::Neutral, Ink::Text),
    };
    let speaker = ui::chip(look, tone, row.who.clone());
    let message_text = folder.and_then(|folder| {
        let segments = crate::file_links::cached_segments(cache, folder, &row.text)?.to_vec();
        let has_link = segments.iter().any(|segment| segment.link.is_some());
        has_link.then(|| {
            ui::linked_text(
                look,
                Role::Body,
                segments
                    .into_iter()
                    .map(|segment| (segment.text, segment.link))
                    .collect(),
                {
                    let folder = folder.to_string();
                    move |file| Msg::FileLinkClick(folder.clone(), file)
                },
            )
        })
    });
    let message = ui::tile(
        look,
        Tile::Raised,
        message_text.unwrap_or_else(|| ui::tc(look, Role::Body, ink, row.text.clone()).into()),
    );
    column![speaker, message].spacing(ui::tokens::SP1).into()
}

fn suggestion_list(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP1);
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
    if let Some(kind) = app.chat.active_kind() {
        body = body.push(ui::t(
            look,
            Role::Secondary,
            format!("Reply to {}", kind.label()),
        ));
    }
    let input = ui::field(look, "Type a message…", app.chat.draft.clone())
        .id(composer_id())
        .on_input(Msg::ChatDraft)
        .on_submit(Msg::ChatSend);
    let send = ui::btn(look, Kind::Primary, "Send")
        .on_press_maybe(app.chat.active_session().map(|_| Msg::ChatSend));
    body.push(
        row![input, send]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
    )
    .into()
}
