//! The relay menu that hands the chat over, and the dialogs the chat asks with.

use super::home_marks::agent_mark;
use crate::app::{App, ComposeMsg, Msg, SwitchMsg};
use crate::chat_compose::{limit_of, ChatMenu};
use crate::pane::{Kind, Pane};
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Lead, Look, Role};
use iced::widget::{column, row, Row, Space};
use iced::{Element, Length};

const MENU_WIDTH: f32 = 300.0;
const PREVIEW_WIDTH: f32 = 640.0;
const PREVIEW_HEIGHT: f32 = 320.0;
const AGENTS: [Kind; 3] = [Kind::Claude, Kind::Codex, Kind::Antigravity];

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

fn hint_of(app: &App, kind: Kind, pane: Option<&Pane>, active: bool) -> String {
    let Some(pane) = pane else {
        let missing = app.chat.compose.missing.contains(&kind);
        return if missing { "not installed" } else { "not open" }.into();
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

/// The relay menu: a named agent takes the chat.
pub(super) fn handover<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let button = ui::icon_btn(
        look,
        icons::RELAY,
        "Hand the chat over",
        IconSize::Md,
        app.chat.compose.menu == Some(ChatMenu::Agents),
        Some(Msg::Compose(ComposeMsg::Menu(Some(ChatMenu::Agents)))),
    );
    let menu = (app.chat.compose.menu == Some(ChatMenu::Agents)).then(|| {
        // The header can be dark in a light theme; the menu floats over the page and keeps the page's colours.
        menu(app, &Look::new(crate::theme::palette_of(&app.settings)))
    });
    ui::anchored(button, menu, Msg::Compose(ComposeMsg::Menu(None)))
}

fn menu<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut items = vec![ui::menu_group(look, "Switch agent")];
    let mut previews = Vec::new();
    for kind in AGENTS {
        let pane = pane_of(app, kind);
        let active = pane.is_some_and(|p| app.chat.active_session() == Some(p.snapshot.session));
        let hint = hint_of(app, kind, pane, active);
        let target = pane
            .filter(|_| hint == "switch")
            .map(|p| p.snapshot.session);
        let start = (pane.is_none() && hint != "not installed").then_some(SwitchMsg::Start(kind));
        let press = target.map(SwitchMsg::Pick).or(start).map(Msg::Switch);
        let label = match pane.filter(|p| !active && p.name != kind.label()) {
            Some(pane) => format!("{} · {}", kind.label(), ui::fit_text(&pane.name, 20)),
            None => kind.label().to_string(),
        };
        items.push(ui::menu_item(
            look,
            Lead::Element(agent_mark(look, kind, app.settings.theme)),
            label,
            Some(if pane.is_none() && hint != "not installed" {
                "start".to_string()
            } else {
                hint
            }),
            active,
            press,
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
    if app.chat.handover_file.is_some() {
        previews.push(ui::menu_item(
            look,
            Lead::None,
            "Reveal handover",
            None,
            false,
            Some(Msg::RevealHandover),
        ));
    }
    if !previews.is_empty() {
        items.push(ui::menu_separator(look));
        items.extend(previews);
    }
    ui::menu(look, MENU_WIDTH, items)
}

/// The question before a session is handed the chat, or while the agent that leaves is working.
fn switch_dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let named = |session| app.panes.iter().find(|p| p.snapshot.session == session);
    let from = app.chat.active_kind()?.label();
    let (title, words, actions) = if let Some(to) = app.chat.ask_working {
        let target = named(to)?.kind.label();
        (
            format!("{from} is working"),
            format!("Switching to {target} now would put two agents in the same folder. Stop {from}, or let it finish its turn first."),
            vec![
                (ui::Kind::Default, format!("Stop {from} and switch"), SwitchMsg::StopAndSwitch),
                (ui::Kind::Primary, format!("Switch when {from} finishes"), SwitchMsg::WhenDone),
            ],
        )
    } else {
        let pane = named(app.chat.confirm_to?)?;
        let name = ui::isolate(&pane.name);
        (
            format!("Hand the chat to {name}?"),
            format!("{} in that session was not started for this chat. The handover is typed into it and comes out of its quota.", pane.kind.label()),
            vec![(ui::Kind::Primary, format!("Hand over to {name}"), SwitchMsg::Confirm)],
        )
    };
    let mut row = Row::new()
        .spacing(ui::tokens::SP2)
        .push(Space::new().width(Length::Fill))
        .push(ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(Msg::Switch(SwitchMsg::Cancel)));
    for (kind, label, press) in actions {
        row = row.push(ui::btn(look, kind, label).on_press(Msg::Switch(press)));
    }
    let body = column![
        ui::t(look, Role::DialogTitle, title),
        ui::tc(look, Role::Secondary, Ink::Text2, words),
        row,
    ]
    .spacing(ui::tokens::SP3);
    Some(ui::dialog_layer(
        look,
        ui::dialog_card(look, PREVIEW_WIDTH, body),
    ))
}

/// The clear confirmation, or the preview of what another agent would be handed.
pub(super) fn dialogs(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    if !app.chat_shown() {
        return None;
    }
    if let Some(dialog) = switch_dialog(app, &look) {
        return Some(dialog);
    }
    if let Some(path) = &app.chat.compose.viewing {
        let handle = app
            .chat
            .attachments
            .iter()
            .find(|attachment| &attachment.path == path)
            .and_then(|attachment| attachment.image.as_ref())?;
        let close = ui::btn(&look, ui::Kind::Default, "Close")
            .on_press(Msg::Compose(ComposeMsg::View(None)));
        let body = column![
            ui::image_full_handle(handle.clone(), PREVIEW_HEIGHT),
            row![Space::new().width(Length::Fill), close]
        ]
        .spacing(ui::tokens::SP3);
        let card = ui::dialog_card(&look, PREVIEW_WIDTH, body);
        return Some(ui::dialog_layer(&look, card));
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
            .on_press(Msg::Switch(SwitchMsg::Pick(*session))),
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
