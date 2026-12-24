//! The Commands card, the row menus and the dialogs.

use super::{card, clock, empty};
use crate::app::in_chat::CONTINUE_ID;
use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Ink, Kind, Lead, Look, Role, Tone};
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// Commands listed before "Show all".
const SHOWN: usize = 12;
const MENU: f32 = 220.0;
const DIALOG_HEIGHT: f32 = 320.0;

fn chat(message: InChatMsg) -> Msg {
    Msg::InChat(message)
}

pub(super) fn commands_card(look: &Look, state: &SessionState) -> Element<'static, Msg> {
    let commands = &state.inventory.commands;
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if commands.count == 0 {
        content = content.push(empty(look, "No commands run yet."));
    }
    let shown = if state.ui.all_commands {
        commands.recent.len()
    } else {
        SHOWN.min(commands.recent.len())
    };
    for run in &commands.recent[..shown] {
        let title = if run.description.is_empty() {
            &run.text
        } else {
            &run.description
        };
        let mut row = ui::list_row(look, title.clone())
            .light()
            .lead(Lead::Icon(icons::TERMINAL))
            .meta(clock(run.at_ms))
            .on_press(chat(InChatMsg::Menu(vec![(
                "Copy command".into(),
                RowAction::Copy(run.text.clone()),
            )])));
        if !run.description.is_empty() {
            row = row.secondary(run.text.clone());
        }
        if run.by_helper {
            row = row.trailing(ui::chip(look, Tone::Muted, "helper").size(ui::ChipSize::Sm));
        }
        if run.failed {
            row = row.trailing(ui::chip(look, Tone::Error, "failed").size(ui::ChipSize::Sm));
        }
        content = content.push(super::live_row(
            look,
            state,
            &format!("command:{}", run.id),
            row,
        ));
    }
    if shown < commands.recent.len() {
        let words = if commands.count > commands.recent.len() {
            format!("Show the latest {}", commands.recent.len())
        } else {
            format!("Show all {}", commands.recent.len())
        };
        content = content.push(
            ui::btn(look, Kind::Ghost, words)
                .size(ui::Size::Sm)
                .on_press(chat(InChatMsg::AllCommands)),
        );
    }
    let count = match (commands.count, commands.failed) {
        (0, _) => String::new(),
        (count, 0) => count.to_string(),
        (count, failed) => format!("{count} · {failed} failed"),
    };
    card(look, state, ChatCard::Commands, count, false, content)
}

fn entry<'a>(look: &Look, label: &str, action: &RowAction) -> Element<'a, Msg> {
    let press =
        (!matches!(action, RowAction::Nothing)).then(|| chat(InChatMsg::Do(action.clone())));
    match action {
        RowAction::Separator => ui::menu_separator(look),
        RowAction::StopPort(..) => ui::menu_danger(look, label, press),
        _ => ui::menu_item(look, Lead::None, label, None, false, press),
    }
}

fn menu<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (entries, at) = app.panel.session.ui.menu.as_ref()?;
    let items: Vec<Element<'a, Msg>> = entries
        .iter()
        .map(|(label, action)| entry(look, label, action))
        .collect();
    let tall = 34.0 * items.len() as f32 + 8.0;
    let x = at.x.min(app.window.width - MENU - ui::tokens::SP2).max(0.0);
    let y =
        at.y.min(app.window.height - tall - ui::tokens::SP2)
            .max(0.0);
    Some(ui::popup_layer(
        ui::menu(look, MENU, items),
        ui::Anchor::At(x, y),
        chat(InChatMsg::CloseMenu),
    ))
}

fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let next = app.panel.session.ui.next.as_ref()?;
    let agent = crate::app::LAUNCHERS[next.launcher].0.label();
    let editor = ui::message_box(
        look,
        &next.message,
        CONTINUE_ID,
        "",
        |action| chat(InChatMsg::ContinueEdit(action)),
        DIALOG_HEIGHT,
    );
    let hint = match &next.saved {
        Some(Some(_)) => "Dawsha saved the full conversation to a file. This message tells the new agent to read it first. Edit it freely. The pane you continue from keeps running.",
        Some(None) => "This summary is what Dawsha sends as the first message. Edit it freely. The pane you continue from keeps running.",
        None => "This is the first message of the new session. It starts in the same folder. Edit it freely; this session keeps running.",
    };
    let mut body =
        column![ui::tc(look, Role::Secondary, Ink::Text2, hint)].spacing(ui::tokens::SP2);
    match &next.saved {
        Some(Some(path)) => body = body.push(saved_row(look, path)),
        Some(None) => {
            body = body.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                "No saved conversation was found for this pane (a new session or a shell tab), so this summary uses the recent terminal output instead.",
            ));
        }
        None => {}
    }
    body = body.push(container(editor).width(Length::Fill));
    if let Some(error) = &next.error {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let actions = vec![
        ui::btn(look, Kind::Ghost, "Cancel")
            .on_press(chat(InChatMsg::ContinueCancel))
            .into(),
        ui::btn(look, Kind::Primary, format!("Start {agent} with this"))
            .on_press(chat(InChatMsg::ContinueStart))
            .into(),
    ];
    let title = match next.saved {
        Some(_) => format!("Continue in {agent}"),
        None => "Continue in a new session".to_owned(),
    };
    let frame = ui::dialog_frame(look, title, body.into(), actions);
    Some(ui::dialog::dialog_layer(look, frame))
}

/// Where the conversation was saved: the file's name, then Show in folder and Copy path.
fn saved_row<'a>(look: &Look, path: &std::path::Path) -> Element<'a, Msg> {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    row![
        ui::icon_ink(look, ui::icons::FILE, ui::tokens::ICON_MD, Ink::Text2),
        iced::widget::container(ui::line(
            look,
            Role::Secondary,
            Ink::Text,
            ui::shorten(&name, 34),
        ))
        .width(Length::Fill)
        .clip(true),
        ui::btn(look, Kind::Ghost, "Show in folder")
            .size(ui::Size::Sm)
            .on_press(chat(InChatMsg::RevealSaved)),
        ui::btn(look, Kind::Ghost, "Copy path")
            .size(ui::Size::Sm)
            .on_press(chat(InChatMsg::CopySaved)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .into()
}

fn stop_port<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let Some(crate::services_ui::Ask::StopPort {
        title,
        body,
        confirm,
        ..
    }) = app.panel.session.ui.stop.as_ref()
    else {
        return None;
    };
    let text = ui::tc(look, Role::Secondary, Ink::Text2, body.clone());
    let actions = vec![
        ui::btn(look, Kind::Ghost, "Cancel")
            .on_press(chat(InChatMsg::StopNo))
            .into(),
        ui::btn(look, Kind::Danger, confirm.clone())
            .on_press(chat(InChatMsg::StopYes))
            .into(),
    ];
    let frame = ui::dialog_frame(look, title, text.into(), actions);
    Some(ui::dialog::dialog_layer(look, frame))
}

fn replace_export<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let (_, name) = app.panel.usage.replace.as_ref()?;
    let body = ui::confirm(
        look,
        ui::Verb::Overwrite,
        "file",
        name,
        "is already in that folder and will be replaced by this export.",
        Msg::UsageExportReplace(true),
        Msg::UsageExportReplace(false),
    );
    Some(ui::dialog::dialog_layer(look, body))
}

/// The open row menu and dialog, to draw over the window.
pub(in crate::view) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    menu(app, look)
        .into_iter()
        .chain(dialog(app, look))
        .chain(stop_port(app, look))
        .chain(replace_export(app, look))
        .collect()
}
