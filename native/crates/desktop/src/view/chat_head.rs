//! The line above the thread: which agent takes the box, handing the chat over, and the dialogs the chat asks with.

use crate::app::{App, ComposeMsg, DockMsg, Msg};
use crate::chat_compose::{limit_of, ChatMenu};
use crate::pane::{Kind, Pane};
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Lead, Look, Role, Tone};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Row, Space};
use iced::{Element, Length};

const MENU_WIDTH: f32 = 300.0;
const PREVIEW_WIDTH: f32 = 640.0;
const PREVIEW_HEIGHT: f32 = 320.0;
const AGENTS: [Kind; 3] = [Kind::Claude, Kind::Codex, Kind::Antigravity];

pub(super) fn bar<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut chips = Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    for pane in app.panes.iter().filter(|pane| pane.kind.agent().is_some()) {
        let session = pane.snapshot.session;
        let active = app.chat.active_session() == Some(session);
        chips = chips.push(
            ui::chip(
                look,
                if active { Tone::Accent } else { Tone::Neutral },
                ui::fit_text(&pane.name, 28),
            )
            .on_press_maybe((!active).then_some(Msg::ChatSwitch(session))),
        );
    }
    let mut tools = Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if app.chat.handover_file.is_some() {
        tools = tools.push(
            ui::btn(look, ui::Kind::Ghost, "Reveal handover")
                .size(ui::Size::Sm)
                .on_press(Msg::RevealHandover),
        );
    }
    if let Some(session) = app.chat.active_session() {
        let watched = app.chat.compose.watched.contains(&session);
        if watched || app.chat.compose.screen.working {
            let label = if watched {
                "You'll be told when this is done. Click to cancel."
            } else {
                "Tell me when this is done"
            };
            tools = tools.push(ui::icon_btn(
                look,
                icons::BELL,
                label,
                IconSize::Md,
                watched,
                Some(Msg::Dock(DockMsg::Bell(session))),
            ));
        }
        tools = tools.push(handover(app, look));
    }
    row![container(chips).width(Length::Fill).clip(true), tools]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center)
        .into()
}

fn pane_of(app: &App, kind: Kind) -> Option<&Pane> {
    let active = app.chat.active_session();
    let open = || {
        app.panes
            .iter()
            .filter(move |pane| pane.kind == kind && !pane.ended())
    };
    open()
        .find(|pane| active == Some(pane.snapshot.session))
        .or_else(|| open().next())
}

fn hint_of(app: &App, pane: Option<&Pane>, active: bool) -> String {
    let Some(pane) = pane else {
        return "not running".into();
    };
    if active {
        return "active".into();
    }
    let status = pane
        .agent_session
        .as_ref()
        .and_then(|id| app.live.statuses.get(id));
    match limit_of(status, chrono::Utc::now().timestamp_millis()) {
        Some(_) => "limit reached".into(),
        None => "switch".into(),
    }
}

fn handover<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let button = ui::icon_btn(
        look,
        icons::RELAY,
        "Hand the chat over",
        IconSize::Md,
        app.chat.compose.menu == Some(ChatMenu::Agents),
        Some(Msg::Compose(ComposeMsg::Menu(Some(ChatMenu::Agents)))),
    );
    let menu = (app.chat.compose.menu == Some(ChatMenu::Agents)).then(|| {
        let mut items = vec![ui::menu_group(look, "Switch agent")];
        let mut previews = Vec::new();
        for kind in AGENTS {
            let pane = pane_of(app, kind);
            let active =
                pane.is_some_and(|p| app.chat.active_session() == Some(p.snapshot.session));
            let hint = hint_of(app, pane, active);
            let target = pane
                .filter(|_| hint == "switch")
                .map(|p| p.snapshot.session);
            items.push(ui::menu_item(
                look,
                Lead::None,
                kind.label(),
                Some(hint),
                active,
                target.map(Msg::ChatSwitch),
            ));
            if let Some(session) = target {
                previews.push(ui::menu_item(
                    look,
                    Lead::None,
                    format!("Preview what {} gets…", kind.label()),
                    None,
                    false,
                    Some(Msg::Compose(ComposeMsg::Preview(session))),
                ));
            }
        }
        if !previews.is_empty() {
            items.push(ui::menu_separator(look));
            items.extend(previews);
        }
        ui::menu(look, MENU_WIDTH, items)
    });
    ui::anchored(button, menu, Msg::Compose(ComposeMsg::Menu(None)))
}

/// The clear confirmation, or the preview of what another agent would be handed.
pub(super) fn dialogs(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    if app.layout != crate::app::Layout::Chat {
        return None;
    }
    if let Some(session) = app.chat.compose.clearing {
        let pane = app.panes.iter().find(|x| x.snapshot.session == session)?;
        let question = ui::confirm(
            &look,
            ui::Verb::Clear,
            "session",
            &pane.name,
            "will forget what was said so far. This sends /clear.",
            Msg::Compose(ComposeMsg::Clear),
            Msg::Compose(ComposeMsg::CancelClear),
        );
        return Some(ui::dialog_layer(&look, question));
    }
    let (session, text) = app.chat.compose.preview.as_ref()?;
    let pane = app.panes.iter().find(|x| x.snapshot.session == *session)?;
    let name = pane.kind.label();
    let actions = row![
        Space::new().width(Length::Fill),
        ui::btn(&look, ui::Kind::Default, "Cancel")
            .on_press(Msg::Compose(ComposeMsg::ClosePreview)),
        ui::btn(&look, ui::Kind::Primary, format!("Switch to {name}"))
            .on_press(Msg::ChatSwitch(*session)),
    ]
    .spacing(ui::tokens::SP2);
    let body = column![
        ui::t(&look, Role::DialogTitle, format!("What {name} gets")),
        ui::tc(
            &look,
            Role::Secondary,
            Ink::Text2,
            format!("That comes out of {name}'s quota.")
        ),
        ui::scroll_fit(
            &look,
            ui::t(&look, Role::MonoSm, text.as_str()),
            PREVIEW_HEIGHT
        ),
        actions,
    ]
    .spacing(ui::tokens::SP3);
    let card = ui::dialog_card(&look, PREVIEW_WIDTH, body);
    Some(ui::dialog_layer(&look, card))
}
