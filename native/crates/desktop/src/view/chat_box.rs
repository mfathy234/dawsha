//! The message box: the note about a full context, the attached pictures, what is offered while typing and the box itself.

use crate::app::{composer_id, App, BoxKey, ComposeMsg, Msg};
use crate::chat_compose::{context_percent, ChatMenu, RowAction, CONTEXT_NOTE_AT, EDITOR_MAX};
use crate::model_list::short_name;
use crate::ui::{self, icons, IconSize, Ink, Lead, Look, Role};
use dawsha_core::ids::SessionId;
use iced::alignment::Alignment;
use iced::keyboard::{key::Named, Key};
use iced::widget::{container, row, Column, Row, Space};
use iced::{Element, Length};

const LIST_HEIGHT: f32 = 240.0;
const BOX_REST: f32 = 130.0;
/// The narrowest panes whose box has room for the keys beside the placeholder.
const HINT_ONE_LINE: f32 = 660.0;
const HINT_TWO_LINES: f32 = 460.0;
const THUMB: f32 = 24.0;
const METER: f32 = 48.0;
const MENU_WIDTH: f32 = 300.0;

pub(super) fn area<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    // What comes and goes sits in one place of its own, so the box keeps the keyboard when it does.
    let mut above = Column::new().spacing(ui::tokens::SP2);
    let mut any = false;
    if let Some(quotes) = app
        .chat
        .active_session()
        .and_then(|session| app.chat.quotes.get(&session))
        .filter(|quotes| !quotes.items.is_empty())
    {
        above = above.push(quote_rows(look, quotes));
        any = true;
    }
    if let Some(note) = context_note(app, look) {
        above = above.push(note);
        any = true;
    }
    if !app.chat.attachments.is_empty() {
        above = above.push(chips(app, look));
        any = true;
    }
    if let Some(list) = completion(app, look) {
        above = above.push(list);
        any = true;
    }
    let input = ui::spotlight::mark("tour-chat-input", message_box(app, look));
    let gap = if any { ui::tokens::SP2 } else { 0.0 };
    Column::new()
        .push(above.padding(iced::Padding::ZERO.bottom(gap)))
        .push(input)
        .into()
}

/// The question before a parked message is removed.
pub(super) fn parked_dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let id = app.chat.parked_remove.as_deref()?;
    let session = app.chat.active_session()?;
    let items = crate::app::chat_park::list(app, session);
    let item = items.iter().find(|item| item.id == id)?;
    let title = ui::fit_width(crate::app::chat_park::title(item), 260.0, Role::Body, None);
    let answer = |yes| Msg::Compose(ComposeMsg::ParkedRemove(yes));
    let question = ui::dialog_frame(
        look,
        "Remove a parked message",
        ui::t(
            look,
            Role::Body,
            format!("Remove the parked message \"{title}\"? It cannot be brought back."),
        )
        .into(),
        vec![
            ui::btn(look, ui::Kind::Default, "Cancel")
                .on_press(answer(false))
                .into(),
            ui::btn(look, ui::Kind::Danger, "Remove message")
                .on_press(answer(true))
                .into(),
        ],
    );
    Some(ui::dialog_layer(look, question))
}

/// The parked messages over the box, newest first.
fn parked_list<'a>(look: &Look, items: &'a [crate::parked::ParkedMessage]) -> Element<'a, Msg> {
    const WIDTH: f32 = 340.0;
    let now = crate::services::now_millis().max(0).unsigned_abs();
    let mut rows = Column::new().spacing(ui::tokens::SP1);
    for item in items {
        let files = item.attachments.len() + item.missing_attachments.len();
        let when = crate::updates::format_ago(item.parked_at, now);
        let detail = match files {
            0 => when,
            1 => format!("{when}, 1 file"),
            _ => format!("{when}, {files} files"),
        };
        let title = crate::app::chat_park::title(item).to_owned();
        let face = Column::new()
            .push(ui::fit_line(look, Role::Secondary, Ink::Text, title))
            .push(ui::tc(look, Role::Caption, Ink::Text3, detail))
            .width(Length::Fill);
        let bring = Msg::Compose(ComposeMsg::ParkedBring(item.id.clone()));
        let remove = Msg::Compose(ComposeMsg::ParkedRemoveAsk(item.id.clone()));
        rows = rows.push(
            row![
                container(ui::content_button(look, ui::Kind::Ghost, face, bring))
                    .width(Length::Fill),
                ui::icon_btn(
                    look,
                    icons::TRASH,
                    "Remove",
                    IconSize::Sm,
                    false,
                    Some(remove),
                )
            ]
            .spacing(ui::tokens::SP1)
            .align_y(Alignment::Center),
        );
    }
    let help = ui::tc(
        look,
        Role::Caption,
        Ink::Text3,
        crate::shortcuts::shown(
            "Ctrl+S puts your message aside. In an empty box it brings the last one back.",
        ),
    );
    let body = Column::new()
        .push(ui::scroll_fit(look, rows, 260.0))
        .push(help)
        .spacing(ui::tokens::SP2);
    ui::card(look, body)
        .padding(ui::tokens::SP2)
        .width(Length::Fixed(WIDTH))
        .into()
}

fn quote_rows<'a>(look: &Look, quotes: &'a crate::quotes::QuoteList) -> Element<'a, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP1);
    for (index, item) in quotes.items.iter().enumerate() {
        let excerpt = ui::tip_on(
            look,
            ui::fit_line(look, Role::Secondary, Ink::Text2, item.quote.clone()),
            item.quote.clone(),
        );
        let comment_id =
            iced::widget::Id::from(format!("chat-quote-comment-{}-{index}", quotes.session.0));
        let comment = ui::field(look, "Add a comment", item.comment.clone())
            .id(comment_id)
            .on_input(move |text| Msg::Compose(ComposeMsg::QuoteComment(index, text)))
            .on_submit(Msg::Compose(ComposeMsg::QuoteCommentSubmit));
        let remove = ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Remove quote",
            IconSize::Sm,
            false,
            Some(Msg::Compose(ComposeMsg::RemoveQuote(index))),
        );
        let row = row![
            ui::icon(icons::SPEECH, look.p.text3),
            container(excerpt).width(Length::Fill),
            remove
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
        list = list.push(
            Column::new()
                .push(row)
                .push(comment)
                .spacing(ui::tokens::SP1),
        );
    }
    ui::card(look, ui::scroll_fit(look, list, 168.0))
        .padding([ui::tokens::SP2, ui::tokens::SP4])
        .width(Length::Fill)
        .into()
}

/// "116k of 258k tokens" when the log gave both, else the share, as the released popover words it.
fn context_heading(app: &App, percent: u8) -> String {
    let counts =
        active_status(app).and_then(|status| status.context_tokens.zip(status.context_window));
    match counts {
        Some((tokens, window)) => format!(
            "Context · {} of {} tokens",
            crate::format::format_tokens(tokens as f64),
            crate::format::format_tokens(window as f64)
        ),
        None => format!("Context · {percent}% full"),
    }
}

/// The status line's context share for the active agent.
fn context_of(app: &App) -> Option<u8> {
    let status = active_status(app)?;
    context_percent(status.context_percent)
}

fn active_status(app: &App) -> Option<&dawsha_status::StatusInfo> {
    let session = app.chat.active_session()?;
    let pane = app.panes.iter().find(|p| p.snapshot.session == session)?;
    app.live.statuses.get(pane.agent_session.as_ref()?)
}

fn context_note(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let percent = context_of(app).filter(|p| *p >= CONTEXT_NOTE_AT)?;
    if app.chat.compose.note_dismissed {
        return None;
    }
    let name = app.chat.active_kind()?.label();
    let text = format!(
        "Context is {percent}% full. Compact now so {name} doesn't do it in the middle of the next task."
    );
    let actions = row![
        ui::btn(look, ui::Kind::Ghost, "Not now")
            .size(ui::Size::Sm)
            .on_press(Msg::Compose(ComposeMsg::DismissNote)),
        ui::btn(look, ui::Kind::Primary, "Compact")
            .size(ui::Size::Sm)
            .on_press(Msg::Compose(ComposeMsg::Compact)),
    ]
    .spacing(ui::tokens::SP2);
    Some(ui::callout(
        look,
        ui::Severity::Warning,
        text,
        Some(actions.into()),
    ))
}

fn chips<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut chips = Row::new().spacing(ui::tokens::SP2);
    for attachment in &app.chat.attachments {
        let name = attachment
            .path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&attachment.path);
        let name = ui::tc(look, Role::Secondary, Ink::Text2, ui::fit_text(name, 28));
        let remove = ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Remove this file",
            IconSize::Sm,
            false,
            Some(Msg::ChatRemoveImage(attachment.path.clone())),
        );
        let face: Element<'a, Msg> = match &attachment.image {
            Some(handle) => {
                let face = row![ui::image_preview_sized(handle.clone(), THUMB, THUMB), name]
                    .spacing(ui::tokens::SP2)
                    .align_y(Alignment::Center);
                ui::content_button(
                    look,
                    ui::Kind::Ghost,
                    face,
                    Msg::Compose(ComposeMsg::View(Some(attachment.path.clone()))),
                )
            }
            None => row![ui::icon(icons::FILE, look.p.text3), name]
                .spacing(ui::tokens::SP2)
                .align_y(Alignment::Center)
                .into(),
        };
        let chip = row![face, remove]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        chips = chips.push(ui::tile(look, ui::Tile::Raised, chip).padding(ui::tokens::SP1));
    }
    chips.wrap().into()
}

fn completion(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let list = app.chat.compose.complete.as_ref()?;
    let mut rows = Column::new();
    let (mut pushed, mut lit) = (0, None);
    for (index, item) in list.rows.iter().enumerate() {
        if let Some(group) = item.group {
            rows = rows.push(ui::menu_group(look, group));
            pushed += 1;
        }
        let mut face = row![
            ui::t(look, Role::Label, ui::isolate(&item.name)),
            container(ui::fit_line(
                look,
                Role::Secondary,
                Ink::Text3,
                item.description.clone()
            ))
            .width(Length::Fill),
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center);
        if matches!(item.action, RowAction::Insert(_)) && !item.kind.is_empty() {
            face = face.push(ui::tc(look, Role::Caption, Ink::Text3, item.kind.clone()));
        }
        if index == list.selected {
            lit = Some(pushed);
        }
        rows = rows.push(ui::press_row_lit(
            look,
            container(face).padding([0.0, ui::tokens::SP2]),
            index == list.selected,
            Msg::Compose(ComposeMsg::Pick(index)),
        ));
        pushed += 1;
    }
    let mark = ui::slide::Mark::Row {
        fill: look.press,
        inset: 0.0,
        radius: ui::tokens::R_TILE,
    };
    let rows = ui::slide::glide(rows, lit, list.selected, mark);
    let shown = ui::scroll_fit(look, rows, room(app, LIST_HEIGHT));
    Some(
        ui::card(look, shown)
            .padding(ui::tokens::SP1)
            .width(Length::Fill)
            .into(),
    )
}

fn placeholder(app: &App) -> String {
    let screen = &app.chat.compose.screen;
    if app.chat.active_kind().is_none() {
        return "Type a message…".into();
    }
    let name = short_name(&crate::app::chosen_model(app).model);
    if screen.ended {
        "This session has ended.".into()
    } else if screen.approval || screen.ask.is_some() {
        "Waiting for your answer above.".into()
    } else if screen.menu {
        "Show the terminal to answer the menu.".into()
    } else if super::chat::pane_size(app).is_some_and(|(width, height)| {
        width
            < if super::chat::short_pane(width, height) {
                HINT_ONE_LINE
            } else {
                HINT_TWO_LINES
            }
    }) {
        format!("Ask {name}")
    } else {
        format!("Ask {name} anything, or type @ to ask another model once")
    }
}

/// `most`, or as much of it as a low pane leaves beside the box's tools and the pane's head.
fn room(app: &App, most: f32) -> f32 {
    super::chat::pane_size(app).map_or(most, |(_, height)| (height - BOX_REST).clamp(36.0, most))
}

fn message_box<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let compose = &app.chat.compose;
    let session = app.chat.active_session().unwrap_or(SessionId(0));
    let enabled = app.chat.active_session().is_some() && !compose.screen.blocked();
    let listing = compose.complete.is_some();
    let (first, last) = (compose.on_first_line(), compose.on_last_line());
    let short = super::chat::tight(app);
    ui::composer(
        look,
        &compose.editor,
        composer_id(session),
        placeholder(app),
        enabled,
        room(app, EDITOR_MAX),
        |action| Msg::Compose(ComposeMsg::Edit(action)),
        move |press| {
            if press.modifiers.command() && press.key.to_latin(press.physical_key) == Some('s') {
                return Some(Msg::Compose(ComposeMsg::Park));
            }
            let pasting =
                press.modifiers.command() && press.key.to_latin(press.physical_key) == Some('v');
            if pasting {
                return Some(Msg::Compose(ComposeMsg::Paste));
            }
            let Key::Named(named) = press.key else {
                return None;
            };
            let key = match named {
                Named::Enter if !press.modifiers.shift() => BoxKey::Enter,
                Named::ArrowUp if listing || first => BoxKey::Up,
                Named::ArrowDown if listing || last => BoxKey::Down,
                Named::Tab if listing || !press.modifiers.shift() => BoxKey::Tab,
                Named::Escape => BoxKey::Escape,
                _ => return None,
            };
            Some(Msg::Compose(ComposeMsg::Key(key)))
        },
        tools(app, look, short),
        short,
    )
}

fn tools<'a>(app: &'a App, look: &Look, short: bool) -> Element<'a, Msg> {
    let screen = &app.chat.compose.screen;
    let session = app.chat.active_session();
    let mut bar = row![ui::icon_btn(
        look,
        icons::PLUS,
        "Attach image",
        IconSize::Md,
        false,
        session.map(|_| Msg::ChatPickImage)
    )]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    for button in super::chat_picker::buttons(app, look) {
        bar = bar.push(button);
    }
    if !short {
        bar = bar.push(Space::new().width(Length::Fill));
    }
    if let Some((meter, session)) = context_of(app).zip(session) {
        bar = bar.push(context_meter(app, look, meter, session));
    }
    if let Some(left) = super::chat_picker::left(app, look).filter(|_| !short) {
        bar = bar.push(left);
    }
    if let Some(session) = session {
        let items = crate::app::chat_park::list(app, session);
        let count = items.len();
        if count > 0 {
            let button = ui::btn(look, ui::Kind::Ghost, format!("{count} parked"))
                .size(ui::Size::Sm)
                .on_press(Msg::Compose(ComposeMsg::ParkedList(!app.chat.parked_open)));
            let menu = app.chat.parked_open.then(|| parked_list(look, items));
            bar = bar.push(ui::anchored(
                button,
                menu,
                Msg::Compose(ComposeMsg::ParkedList(false)),
            ));
        }
    }
    let has_quotes = session
        .and_then(|session| app.chat.quotes.get(&session))
        .is_some_and(|quotes| !quotes.items.is_empty());
    let empty = app.chat.draft.trim().is_empty() && app.chat.attachments.is_empty() && !has_quotes;
    if screen.working && empty {
        bar = bar.push(
            ui::btn(look, ui::Kind::Default, "Stop")
                .size(ui::Size::Sm)
                .on_press(Msg::Compose(ComposeMsg::Stop)),
        );
    } else if !empty && !screen.blocked() {
        bar = bar.push(
            ui::btn(look, ui::Kind::Primary, "Send")
                .size(ui::Size::Sm)
                .on_press(Msg::ChatSend),
        );
    }
    container(bar)
        .height(Length::Fixed(ui::tokens::H_MD))
        .into()
}

fn context_meter<'a>(
    app: &'a App,
    look: &Look,
    percent: u8,
    session: SessionId,
) -> Element<'a, Msg> {
    let level = if percent >= CONTEXT_NOTE_AT {
        ui::Level::High
    } else {
        ui::Level::Normal
    };
    let face = row![
        container(ui::bar(
            look,
            Some(f32::from(percent) / 100.0),
            ui::BarSize::Sm,
            level,
            false
        ))
        .width(Length::Fixed(METER)),
        ui::t(look, Role::Secondary, format!("{percent}%")),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let button = ui::content_button(
        look,
        ui::Kind::Ghost,
        container(face).padding(ui::tokens::SP1),
        Msg::Compose(ComposeMsg::Menu(Some(ChatMenu::Context))),
    );
    let open = app.chat.compose.menu == Some(ChatMenu::Context);
    let menu = open.then(|| {
        let items = vec![
            ui::menu_group(look, context_heading(app, percent)),
            ui::menu_item(
                look,
                Lead::None,
                "Compact now",
                Some("/compact".into()),
                false,
                Some(Msg::Compose(ComposeMsg::Compact)),
            ),
            ui::menu_item(
                look,
                Lead::None,
                "Clear and start fresh",
                Some("/clear".into()),
                false,
                Some(Msg::Compose(ComposeMsg::AskClear(session))),
            ),
        ];
        ui::menu(look, MENU_WIDTH, items)
    });
    ui::anchored(button, menu, Msg::Compose(ComposeMsg::Menu(None)))
}
