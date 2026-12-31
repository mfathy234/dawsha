//! The "Keyboard shortcuts" rows of Settings and its question before restoring defaults.

use crate::app::palette::CommandMsg;
use crate::app::shortcut_settings::{changed, visible_rows, Pending, Row};
use crate::app::{App, Msg};
use crate::shortcuts::{conflict_text, format_shortcut, shown, Conflict};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::Element;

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

/// One command's row as Settings lists it, with what the keyboard can do on it.
pub(super) struct ShortcutRow<'a> {
    pub group: &'static str,
    pub words: String,
    pub face: Element<'a, Msg>,
    pub record: Msg,
    pub reset: Option<Msg>,
}

fn command_row<'a>(app: &App, look: &Look, item: Row) -> ShortcutRow<'a> {
    let state = &app.keyboard.settings;
    let recording = state.recording.as_deref() == Some(item.id.as_str());
    let control_face: Element<'a, Msg> = if recording {
        ui::line(look, Role::Secondary, Ink::Accent, "Press keys…").into()
    } else {
        match item.keys.first() {
            Some(binding) => ui::palette::keycaps(look, &format_shortcut(binding)),
            None => ui::line(look, Role::Secondary, Ink::Text3, "Add shortcut").into(),
        }
    };
    let keys = item
        .keys
        .first()
        .map(|key| shown(&format_shortcut(key)))
        .unwrap_or_default();
    let record = send(CommandMsg::Record(item.id.clone()));
    let reset = item
        .overridden
        .then(|| send(CommandMsg::Reset(item.id.clone())));
    let mut control = row![].spacing(ui::tokens::SP3).align_y(Vertical::Center);
    if let Some(message) = &reset {
        control = control.push(
            ui::btn(look, Kind::Ghost, "Reset")
                .size(Size::Sm)
                .on_press(message.clone()),
        );
    }
    let mut content = column![ui::palette::key_row(
        look,
        &item.title,
        control.push(control_face),
        recording,
        record.clone(),
    )];
    let mut below = column![].spacing(ui::tokens::SP2);
    let mut extra = false;
    if let Some((_, reason)) = state.notice.as_ref().filter(|(id, _)| *id == item.id) {
        below = below.push(ui::tc(look, Role::Secondary, Ink::Danger, shown(reason)));
        extra = true;
    }
    if let Some(pending) = state.pending.as_ref().filter(|p| p.id == item.id) {
        below = below.push(conflict(look, &item.title, pending));
        extra = true;
    }
    if extra {
        content = content.push(container(below).padding(iced::Padding {
            top: 0.0,
            right: ui::tokens::SP4,
            bottom: ui::tokens::SP3,
            left: ui::tokens::SP4,
        }));
    }
    ShortcutRow {
        group: item.group,
        words: format!("{} {} {keys}", item.group, item.title),
        face: content.into(),
        record,
        reset,
    }
}

/// Asks before every shortcut goes back; `None` while none was changed.
pub(super) fn ask_restore(app: &App) -> Option<Msg> {
    (changed(app) > 0).then(|| send(CommandMsg::AskRestore))
}

/// The search line, and one row for each command.
pub(super) fn parts<'a>(app: &App, look: &Look) -> (Element<'a, Msg>, Vec<ShortcutRow<'a>>) {
    let search = ui::field(look, "Search actions", app.keyboard.settings.query.clone())
        .search()
        .on_input(|query| send(CommandMsg::Search(query)));
    let mut tools = column![Element::from(search)].spacing(ui::tokens::SP2);
    let rows = visible_rows(app);
    if rows.is_empty() {
        tools = tools.push(ui::empty_line(look, "No shortcut matches."));
    }
    let rows = rows
        .into_iter()
        .map(|item| command_row(app, look, item))
        .collect();
    (tools.into(), rows)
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
    let confirm = ui::btn(&look, Kind::Primary, format!("Reset {count}"))
        .on_press(send(CommandMsg::ConfirmRestore));
    let dialog = ui::dialog_frame(
        &look,
        "Reset keyboard shortcuts?",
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
