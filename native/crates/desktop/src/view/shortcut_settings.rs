//! The "Keyboard shortcuts" card of Settings and its question before restoring defaults.

use crate::app::palette::CommandMsg;
use crate::app::shortcut_settings::{changed, visible_rows, Pending, Row};
use crate::app::{App, Msg};
use crate::shortcuts::{conflict_text, format_shortcut, Conflict};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

fn send(message: CommandMsg) -> Msg {
    Msg::Commands(message)
}

fn plural(count: usize) -> String {
    format!("{count} shortcut{}", if count == 1 { "" } else { "s" })
}

fn conflict<'a>(look: &Look, title: &str, pending: &Pending) -> Element<'a, Msg> {
    let text = conflict_text(&pending.conflicts, &pending.binding);
    let mut choices = row![].spacing(ui::tokens::SP2);
    let all_commands = pending
        .conflicts
        .iter()
        .all(|c| matches!(c, Conflict::Command { .. }));
    if all_commands {
        let names: Vec<&str> = pending.conflicts.iter().map(Conflict::title).collect();
        let label = format!("Use it for {title}, remove it from {}", names.join(" and "));
        choices = choices.push(
            ui::btn(look, Kind::Default, label)
                .size(Size::Sm)
                .on_press(send(CommandMsg::Replace)),
        );
    }
    choices = choices.push(
        ui::btn(look, Kind::Ghost, "Keep the old shortcut")
            .size(Size::Sm)
            .on_press(send(CommandMsg::KeepOld)),
    );
    column![
        ui::tc(look, Role::Secondary, Ink::Needs, text),
        choices.wrap()
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn command_row<'a>(app: &App, look: &Look, item: Row) -> Element<'a, Msg> {
    let state = &app.keyboard.settings;
    let recording = state.recording.as_deref() == Some(item.id.as_str());
    let shown: Element<'a, Msg> = if recording {
        ui::line(look, Role::Secondary, Ink::Accent, "Press keys…").into()
    } else {
        match item.keys.first() {
            Some(binding) => ui::palette::keycaps(look, &format_shortcut(binding)),
            None => ui::line(look, Role::Secondary, Ink::Text3, "Not set").into(),
        }
    };
    let reset: Element<'a, Msg> = if item.overridden {
        ui::btn(look, Kind::Ghost, "Reset")
            .size(Size::Sm)
            .on_press(send(CommandMsg::Reset(item.id.clone())))
            .into()
    } else {
        Space::new().into()
    };
    let title = row![
        container(ui::line(look, Role::Body, Ink::Text, item.title.clone()))
            .width(Length::Fill)
            .clip(true),
        ui::palette::key_button(
            look,
            shown,
            recording,
            send(CommandMsg::Record(item.id.clone()))
        ),
        container(reset).width(Length::Fixed(64.0)),
    ]
    .spacing(ui::tokens::SP3)
    .height(Length::Fixed(ui::tokens::H_LG))
    .align_y(Vertical::Center);
    let mut content = column![title].spacing(ui::tokens::SP1);
    if let Some((_, reason)) = state.notice.as_ref().filter(|(id, _)| *id == item.id) {
        content = content.push(ui::tc(look, Role::Secondary, Ink::Danger, *reason));
    }
    if let Some(pending) = state.pending.as_ref().filter(|p| p.id == item.id) {
        content = content.push(conflict(look, &item.title, pending));
    }
    content.into()
}

/// The card.
pub(super) fn card<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let search = ui::field(look, "Search actions", app.keyboard.settings.query.clone())
        .search()
        .on_input(|query| send(CommandMsg::Search(query)));
    let restore = ui::btn(look, Kind::Default, "Restore defaults")
        .on_press_maybe((changed(app) > 0).then(|| send(CommandMsg::AskRestore)));
    let mut body = column![
        ui::t(
            look,
            Role::Secondary,
            "Choose a shortcut, then press a key combination. Esc cancels, Backspace removes it."
        ),
        row![Element::from(search), restore]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center),
    ]
    .spacing(ui::tokens::SP2);
    let rows = visible_rows(app);
    if rows.is_empty() {
        body = body.push(ui::empty_line(look, "No shortcut matches."));
    }
    let mut group = "";
    for item in rows {
        if item.group != group {
            group = item.group;
            let label = ui::line(look, Role::Caption, Ink::Text3, group);
            body = body.push(container(label).padding(iced::Padding {
                top: ui::tokens::SP2,
                ..iced::Padding::ZERO
            }));
        }
        body = body.push(command_row(app, look, item));
    }
    ui::card_headed(look, "Keyboard shortcuts", vec![], body).into()
}

/// The question before every shortcut goes back to its default.
pub(super) fn restore_layer<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    if !app.keyboard.settings.restore_ask {
        return None;
    }
    let look = Look::new(p);
    let count = plural(changed(app));
    let message = ui::tc(
        &look,
        Role::Body,
        Ink::Text2,
        format!("{count} you changed will go back to the defaults."),
    );
    let cancel = ui::btn(&look, Kind::Default, "Cancel").on_press(send(CommandMsg::CancelRestore));
    let confirm = ui::btn(&look, Kind::Primary, format!("Restore {count}"))
        .on_press(send(CommandMsg::ConfirmRestore));
    let dialog = ui::dialog_frame(
        &look,
        "Restore default shortcuts?",
        message.into(),
        vec![cancel.into(), confirm.into()],
    );
    Some(ui::modal(
        &look,
        Space::new(),
        dialog,
        send(CommandMsg::CancelRestore),
    ))
}
