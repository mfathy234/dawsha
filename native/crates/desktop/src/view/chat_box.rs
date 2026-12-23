//! The message box: the note about a full context, the attached pictures, what is offered while typing and the box itself.

use crate::app::{composer_id, App, BoxKey, ComposeMsg, Msg};
use crate::chat_compose::{
    context_percent, ChatMenu, RowAction, CLAUDE_EFFORTS, CLAUDE_MODELS, CONTEXT_NOTE_AT,
    EDITOR_MAX,
};
use crate::pane::Kind;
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
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(note) = context_note(app, look) {
        body = body.push(note);
    }
    if !app.chat.attachments.is_empty() {
        body = body.push(chips(app, look));
    }
    if let Some(list) = completion(app, look) {
        body = body.push(list);
    }
    let input = ui::spotlight::mark("tour-chat-input", message_box(app, look));
    body.push(input).into()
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
    for (index, item) in list.rows.iter().enumerate() {
        if let Some(group) = item.group {
            rows = rows.push(ui::menu_group(look, group));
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
        rows = rows.push(ui::press_row(
            look,
            container(face).padding([0.0, ui::tokens::SP2]),
            index == list.selected,
            Msg::Compose(ComposeMsg::Pick(index)),
        ));
    }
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
    let Some(kind) = app.chat.active_kind() else {
        return "Type a message…".into();
    };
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
        format!("Message {}", kind.label())
    } else {
        format!(
            "Message {}. Enter to send, Shift+Enter for a new line",
            kind.label()
        )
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
    if let Some(picker) = model_picker(app, look) {
        bar = bar.push(picker);
    }
    if !short {
        bar = bar.push(Space::new().width(Length::Fill));
    }
    if let Some((meter, session)) = context_of(app).zip(session) {
        bar = bar.push(context_meter(app, look, meter, session));
    }
    let empty = app.chat.draft.trim().is_empty() && app.chat.attachments.is_empty();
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

fn model_picker<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let kind = app.chat.active_kind()?;
    if !matches!(kind, Kind::Claude | Kind::Codex) {
        return None;
    }
    let session = app.chat.active_session()?;
    let model = active_status(app)
        .and_then(|s| s.model_name.clone())
        .unwrap_or_else(|| "Model".into());
    let line = match app.chat.compose.effort.get(&session) {
        Some(effort) => format!("{model} · {effort}"),
        None => model.clone(),
    };
    let working = app.chat.compose.screen.working;
    let open = app.chat.compose.menu == Some(ChatMenu::Model);
    let button = ui::btn(look, ui::Kind::Ghost, line)
        .size(ui::Size::Sm)
        .trailing(icons::CHEVRON_DOWN)
        .on_press_maybe(
            (!working).then_some(Msg::Compose(ComposeMsg::Menu(Some(ChatMenu::Model)))),
        );
    let menu = open.then(|| model_menu(app, look, kind, session, &model));
    Some(ui::anchored_start(
        button,
        menu,
        Msg::Compose(ComposeMsg::Menu(None)),
    ))
}

fn model_menu<'a>(
    app: &'a App,
    look: &Look,
    kind: Kind,
    session: SessionId,
    model: &str,
) -> Element<'a, Msg> {
    let mut items = vec![ui::menu_group(look, "Model")];
    if kind == Kind::Claude {
        let lower = model.to_lowercase();
        for (id, label, hint) in CLAUDE_MODELS {
            let chosen = lower.contains(id);
            items.push(ui::menu_item(
                look,
                Lead::None,
                if chosen { model } else { label },
                (!hint.is_empty()).then(|| hint.to_string()),
                chosen,
                Some(Msg::Compose(ComposeMsg::Model(id))),
            ));
        }
        items.push(ui::menu_separator(look));
        items.push(ui::menu_group(look, "Effort"));
        let current = app.chat.compose.effort.get(&session);
        let mut levels = Row::new().spacing(ui::tokens::SP1);
        for level in CLAUDE_EFFORTS {
            levels = levels.push(
                ui::btn(look, ui::Kind::Ghost, level)
                    .size(ui::Size::Sm)
                    .pressed(current.is_some_and(|c| c == level))
                    .on_press(Msg::Compose(ComposeMsg::Effort(level))),
            );
        }
        items.push(levels.into());
    } else {
        items.push(ui::menu_item(
            look,
            Lead::None,
            "Choose model and reasoning",
            Some("/model".into()),
            false,
            Some(Msg::Compose(ComposeMsg::ModelInAgent)),
        ));
    }
    items.push(ui::menu_group(look, "Applies from your next message"));
    ui::menu(look, MENU_WIDTH, items)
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
