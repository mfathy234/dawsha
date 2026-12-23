//! The Notifications list under the top bar: the saved notices grouped by project, All or Unread, and Clear all
//! behind a confirmation that names what is removed.

use crate::app::clips::NotesMsg;
use crate::app::{notice_action, App, Msg};
use crate::notify_history::{self, HistoryRow};
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Ink, Kind, Lead, Look, SegStyle, Size, Tone, Verb};
use crate::updates::format_ago;

use iced::Element;

pub(super) fn notes_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let rows = &app.notes.rows;
    let fresh = &app.notes.fresh;
    let unread_only = app.notes.unread_only;
    let source = app.notes.source.clone();
    let mut items: Vec<Element<'_, Msg>> = vec![
        ui::menu_group(&look, "Notifications"),
        inset(ui::segmented(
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
                    format!("Unread {}", fresh.len()),
                    unread_only,
                    Msg::Notes(NotesMsg::SetUnreadOnly(true)),
                ),
            ],
        )),
    ];
    let present = notify_history::sources_present(rows);
    if present.len() > 1 {
        items.push(inset(source_filter(&look, &present, source.as_deref())));
    }
    let filter = notify_history::NotesFilter {
        source,
        unread_only,
    };
    let visible = notify_history::visible(rows, &filter, fresh);
    if rows.is_empty() {
        items.push(ui::empty_line(&look, "No notifications yet."));
    } else if visible.is_empty() {
        items.push(ui::empty_line(&look, "Nothing matches."));
    }
    if let Some(problem) = app.notes.problem.as_deref() {
        items.push(ui::empty_line(&look, problem));
    }
    let now = crate::services_ui::now_millis();
    for (name, entries) in notify_history::groups(&visible) {
        items.push(ui::group_header(&look, name, vec![]));
        items.extend(
            entries
                .into_iter()
                .map(|entry| notice_row(&look, entry, now, app)),
        );
    }
    items.push(ui::menu_separator(&look));
    let mark: Element<'_, Msg> = ui::btn(&look, Kind::Ghost, "Mark all read")
        .size(Size::Sm)
        .on_press_maybe((!fresh.is_empty()).then_some(Msg::Notes(NotesMsg::MarkRead)))
        .into();
    items.push(mark);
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

/// Lines a control up with the words of the rows.
fn inset(content: Element<'_, Msg>) -> Element<'_, Msg> {
    iced::widget::container(content)
        .padding([0.0, ui::tokens::SP3])
        .into()
}

/// One chip per source that has entries; the chosen one is filled. "All sources" clears the choice.
fn source_filter<'a>(
    look: &Look,
    present: &[&'static str],
    chosen: Option<&str>,
) -> Element<'a, Msg> {
    let mut chips: Vec<Element<'a, Msg>> = vec![ui::chip(
        look,
        if chosen.is_none() {
            Tone::Accent
        } else {
            Tone::Neutral
        },
        "All sources",
    )
    .on_press(Msg::Notes(NotesMsg::SetSource(None)))
    .into()];
    for key in present {
        let tone = if chosen == Some(key) {
            Tone::Accent
        } else {
            Tone::Neutral
        };
        chips.push(
            ui::chip(look, tone, notify_history::source_label(key))
                .on_press(Msg::Notes(NotesMsg::SetSource(Some((*key).to_string()))))
                .into(),
        );
    }
    iced::widget::row(chips)
        .spacing(ui::tokens::SP1)
        .wrap()
        .into()
}

/// One notice: its kind, with a dot while it is new, where it came from and when, and the button for
/// what can still be done about it. The whole row does the same.
fn notice_row(look: &Look, entry: &HistoryRow, now: i64, app: &App) -> Element<'static, Msg> {
    let (icon, ink) = match entry.kind.as_str() {
        "needs" => (icons::BELL, Ink::Needs),
        "error" => (icons::INFO, Ink::Danger),
        _ => (icons::INFO, Ink::Text3),
    };
    let fresh = app.notes.fresh.contains(&entry.id);
    let source = notify_history::source_label(entry.source_key());
    let ago = format_ago(entry.at.max(0) as u64, now.max(0) as u64);
    let mut row = ui::list_row(look, entry.message.clone())
        .lead(Lead::Element(ui::marked_icon(look, icon, ink, fresh)))
        .secondary(format!("{source} · {ago}"));
    if let Some((label, _)) = notice_action(app, entry) {
        let jump = Msg::Notes(NotesMsg::Jump(entry.id));
        row = row
            .trailing(
                ui::btn(look, Kind::Default, label)
                    .size(Size::Sm)
                    .on_press(jump.clone()),
            )
            .on_press(jump);
    }
    row.into()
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
