//! The Notifications panel under the top bar: what waits for the person first, then the rest by day, All or Unread
//! and by source, and Clear all behind a confirmation that names what is removed.

use crate::app::clips::NotesMsg;
use crate::app::{notice_action, App, Msg};
use crate::notify_history::{self, Entry, HistoryRow, Section};
use crate::theme::Palette;
use crate::ui::note_list::{self, Note};
use crate::ui::{self, icons, tokens::*, Ink, Kind, Look, Role, SegStyle, Size};
use crate::updates::format_ago;
use chrono::{Datelike, TimeZone};

use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

/// How many entries are built before "Show older" is asked for.
const PAGE: usize = 50;

pub(super) fn notes_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let problem = match app.notes.problem.as_deref() {
        Some(problem) => container(ui::empty_line(&look, problem)).padding([SP1, SP4]),
        None => container(Space::new()),
    };
    let parts = vec![
        header(app, &look),
        filters(app, &look),
        problem.into(),
        body(app, &look),
    ];
    ui::popup_layer(
        note_list::panel(&look, parts),
        super::menus::tool_anchor(app, H_MD + 2.0 * SP1),
        Msg::Notes(NotesMsg::Toggle),
    )
}

fn header<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let unread = app.notes.fresh.len();
    let mut head = row![ui::t(look, Role::DialogTitle, "Notifications")]
        .spacing(SP2)
        .align_y(Alignment::Center);
    if unread > 0 {
        head = head.push(ui::inventory::count_chip(look, unread.to_string()));
    }
    head = head.push(Space::new().width(Length::Fill));
    if unread > 0 {
        head = head.push(
            ui::btn(look, Kind::Ghost, "Mark all read")
                .size(Size::Sm)
                .on_press(Msg::Notes(NotesMsg::MarkRead)),
        );
    }
    if !app.notes.rows.is_empty() {
        head = head.push(ui::icon_btn(
            look,
            icons::TRASH,
            "Clear all",
            ui::IconSize::Md,
            false,
            Some(Msg::Notes(NotesMsg::AskClear)),
        ));
    }
    head = head.push(ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        ui::IconSize::Md,
        false,
        Some(Msg::Notes(NotesMsg::Toggle)),
    ));
    container(head)
        .padding(Padding {
            top: SP3,
            right: SP3,
            bottom: SP2,
            left: SP4,
        })
        .into()
}

/// All or Unread, and the source in one picker once there is more than one.
fn filters<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    if app.notes.rows.is_empty() {
        return Space::new().into();
    }
    let unread_only = app.notes.unread_only;
    let tabs = ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "All",
                !unread_only,
                Msg::Notes(NotesMsg::SetUnreadOnly(false)),
            ),
            ui::segment(
                match app.notes.fresh.len() {
                    0 => "Unread".to_string(),
                    count => format!("Unread {count}"),
                },
                unread_only,
                Msg::Notes(NotesMsg::SetUnreadOnly(true)),
            ),
        ],
    );
    let mut line = row![tabs, Space::new().width(Length::Fill)].align_y(Alignment::Center);
    let present = notify_history::sources_present(&app.notes.rows);
    if present.len() > 1 {
        let mut choices = vec![ui::Choice::new("", "All sources")];
        choices.extend(
            present
                .into_iter()
                .map(|key| ui::Choice::new(key, notify_history::source_label(key))),
        );
        let chosen = app.notes.source.as_deref().unwrap_or("");
        line = line.push(ui::compact_picker(look, choices, chosen, |key| {
            Msg::Notes(NotesMsg::SetSource((!key.is_empty()).then_some(key)))
        }));
    }
    container(line)
        .padding(Padding {
            top: 0.0,
            right: SP3,
            bottom: SP2,
            left: SP4,
        })
        .into()
}

fn day_of(at: i64) -> i64 {
    chrono::Local
        .timestamp_millis_opt(at)
        .single()
        .map_or(0, |time| i64::from(time.date_naive().num_days_from_ce()))
}

fn body<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let filter = notify_history::NotesFilter {
        source: app.notes.source.clone(),
        unread_only: app.notes.unread_only,
    };
    let visible = notify_history::visible(&app.notes.rows, &filter, &app.notes.fresh);
    if visible.is_empty() {
        return nothing(app, look);
    }
    let now = crate::services_ui::now_millis();
    let sections = notify_history::sections(&visible, &app.notes.fresh, day_of(now), day_of);
    let total: usize = sections.iter().map(|(_, entries)| entries.len()).sum();
    let limit = if app.notes.older { total } else { PAGE };
    let mut left = limit;
    let mut items = Vec::new();
    for (section, entries) in sections {
        if left == 0 {
            break;
        }
        items.push(ui::group_header(look, section.label(), vec![]));
        for entry in entries.into_iter().take(left) {
            left -= 1;
            items.push(notice_row(app, look, section, entry, now));
        }
    }
    if total > limit {
        items.push(
            ui::btn(look, Kind::Ghost, format!("Show {} older", total - limit))
                .size(Size::Sm)
                .on_press(Msg::Notes(NotesMsg::ShowOlder))
                .into(),
        );
    }
    note_list::list(look, items)
}

/// Why the list is empty, and what to expect of it.
fn nothing<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let (title, sentence) = if app.notes.rows.is_empty() {
        (
            "No notifications yet",
            "Messages that pop up, and sessions that need you, are kept here.",
        )
    } else if app.notes.source.is_some() {
        (
            "Nothing from this source",
            "Choose All sources to see the rest.",
        )
    } else {
        (
            "You are all caught up",
            "New notifications show here until you read them.",
        )
    };
    column![ui::empty(look, title, sentence, vec![])].into()
}

/// The icon of an entry and its ink, by what happened.
fn mark(row: &HistoryRow) -> (icons::Icon, Ink) {
    match (row.source_key(), row.kind.as_str()) {
        (_, "error") => (icons::CIRCLE_ALERT, Ink::Danger),
        ("needs", _) | (_, "needs") => (icons::BELL, Ink::Needs),
        ("limit", _) => (icons::TIMER, Ink::Needs),
        ("done", _) => (icons::CIRCLE_CHECK, Ink::Accent),
        ("pr", _) => (icons::PR_OPEN, Ink::Text2),
        ("http", _) => (icons::NAV_HTTP, Ink::Text2),
        ("service", _) => (icons::SERVER, Ink::Text2),
        _ => (icons::INFO, Ink::Text3),
    }
}

/// One notice. The whole row does what can still be done about it: going to its session shows as a chevron, and
/// anything else is named after the time.
fn notice_row<'a>(
    app: &App,
    look: &Look,
    section: Section,
    entry: Entry<'_>,
    now: i64,
) -> Element<'a, Msg> {
    let found = entry.row;
    let (icon, ink) = mark(found);
    let from = match found.group_name() {
        notify_history::GENERAL_GROUP => {
            notify_history::source_label(found.source_key()).to_string()
        }
        project => ui::isolate(project),
    };
    let ago = format_ago(found.at.max(0) as u64, now.max(0) as u64);
    let mut detail = format!("{from} · {ago}");
    let action = notice_action(app, found);
    if let Some((label, _)) = action
        .as_ref()
        .filter(|(label, _)| *label != "Go to session")
    {
        detail = format!("{detail} · {label}");
    }
    let note = Note {
        id: found.id,
        icon,
        ink,
        title: &found.message,
        detail: ui::ltr(&detail),
        times: entry.times,
        unread: entry.unread,
        quiet: found.source_key() == "app" && section != Section::NeedsYou && found.kind != "error",
        compact: app.settings.more.compact_inventory,
    };
    let jump = action.map(|_| Msg::Notes(NotesMsg::Jump(found.id)));
    note_list::note(look, note, jump)
}

/// The confirmation for Clear all: how many go is in the sentence and on the button.
pub(super) fn notes_clear_dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if !app.notes.ask_clear {
        return None;
    }
    let look = Look::new(p);
    let count = app.notes.rows.len();
    let noun = if count == 1 {
        "1 notification".to_string()
    } else {
        format!("{count} notifications")
    };
    let mut words = if count == 1 {
        "The notification in the list is removed.".to_string()
    } else {
        format!("The {noun} in the list are removed.")
    };
    // With several groups the summary also says how many each one holds.
    let summary = notify_history::clear_summary(&app.notes.rows);
    if let Some(at) = summary.find('(') {
        words = format!("{words} {}", &summary[at..]);
    }
    let cancel = ui::btn(&look, Kind::Default, "Cancel")
        .on_press(Msg::Notes(NotesMsg::CancelClear))
        .into();
    let clear = ui::btn(&look, Kind::Danger, format!("Clear {noun}"))
        .on_press(Msg::Notes(NotesMsg::ConfirmClear))
        .into();
    let card = ui::dialog_frame(
        &look,
        "Clear all notifications?",
        ui::tc(&look, ui::Role::Body, ui::Ink::Text2, words).into(),
        vec![cancel, clear],
    );
    Some(ui::dialog_layer(&look, card))
}
