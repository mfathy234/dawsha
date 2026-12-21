//! The Notifications list under the top bar: the saved notices grouped by project, All or Unread, and Clear all
//! behind a confirmation that names what is removed.

use crate::app::clips::NotesMsg;
use crate::app::{App, Msg};
use crate::notify_history::{self, HistoryRow};
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Kind, Lead, Look, SegStyle, Size, Verb};
use crate::updates::format_ago;

use iced::Element;

pub(super) fn notes_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let rows = &app.notes.rows;
    let unread = notify_history::unread_count(rows);
    let unread_only = app.notes.unread_only;
    let mut items: Vec<Element<'_, Msg>> = vec![
        ui::menu_group(&look, "Notifications"),
        ui::segmented(
            &look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment(
                    "All",
                    !unread_only,
                    Msg::Notes(NotesMsg::SetUnreadOnly(false)),
                ),
                ui::segment(
                    format!("Unread {unread}"),
                    unread_only,
                    Msg::Notes(NotesMsg::SetUnreadOnly(true)),
                ),
            ],
        ),
    ];
    let visible = notify_history::visible(rows, unread_only);
    if rows.is_empty() {
        items.push(ui::empty_line(&look, "No notifications yet."));
    } else if visible.is_empty() {
        items.push(ui::empty_line(&look, "Nothing matches."));
    }
    let now = crate::services_ui::now_millis();
    for (name, entries) in notify_history::groups(&visible) {
        items.push(ui::group_header(&look, name, vec![]));
        items.extend(
            entries
                .into_iter()
                .map(|entry| notice_row(&look, entry, now)),
        );
    }
    items.push(ui::menu_separator(&look));
    let clear: Element<'_, Msg> = ui::btn(&look, Kind::Ghost, "Clear all")
        .size(Size::Sm)
        .on_press_maybe((!rows.is_empty()).then_some(Msg::Notes(NotesMsg::AskClear)))
        .into();
    items.push(clear);
    ui::popup_layer(
        ui::menu(&look, 380.0, items),
        Anchor::TopEnd(ui::tokens::SP4),
        Msg::Notes(NotesMsg::Toggle),
    )
}

fn notice_row(look: &Look, entry: &HistoryRow, now: i64) -> Element<'static, Msg> {
    let (lead, label) = match entry.kind.as_str() {
        "needs" => (icons::BELL, "Needs you"),
        "error" => (icons::INFO, "Error"),
        _ => (icons::INFO, "Info"),
    };
    let ago = format_ago(entry.at.max(0) as u64, now.max(0) as u64);
    ui::list_row(look, entry.message.clone())
        .lead(Lead::Icon(lead))
        .secondary(format!("{label} · {ago}"))
        .into()
}

/// The confirmation for Clear all: the summary of what is removed is on the button.
pub(super) fn notes_clear_dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if !app.notes.ask_clear {
        return None;
    }
    let look = Look::new(p);
    let summary = notify_history::clear_summary(&app.notes.rows);
    let card = ui::confirm(
        &look,
        Verb::Clear,
        "notification list",
        &summary,
        "will be removed from the list.",
        Msg::Notes(NotesMsg::ConfirmClear),
        Msg::Notes(NotesMsg::CancelClear),
    );
    Some(ui::dialog_layer(&look, card))
}
