//! Settings > History and recordings: what Dawsha keeps on this PC.

use super::behaviour;
use super::{line, toggle, Block, Item, Keys};
use crate::app::palette::chats::SearchMsg;
use crate::app::palette::CommandMsg;
use crate::app::{App, Msg};
use crate::recordings::{link_records, unavailable_note};
use crate::ui::{self, icons, Kind, Look};
use iced::widget::row;

fn kept<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let s = &app.settings;
    vec![
        toggle(
            look,
            "Search your chats",
            Some(crate::system_words::on("Keeps an index of your messages and the agents' answers on this PC. Turning it off deletes it.", "Keeps an index of your messages and the agents' answers on this Mac. Turning it off deletes it.").into()),
            s.chat_search,
            Some(Msg::Commands(CommandMsg::Chats(SearchMsg::Enable(
                !s.chat_search,
            )))),
        ).icon(icons::SEARCH),
        toggle(
            look,
            "Clipboard history",
            Some("Keep text I copy in Dawsha. Anything that looks like a token, key or password is never kept.".into()),
            s.clipboard_history,
            Some(Msg::SetClipboardHistory(!s.clipboard_history)),
        ).icon(icons::COPY),
    ]
}

fn recordings<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let on = app.settings.record_sessions;
    let supported = link_records(app.link.as_ref());
    let hint = unavailable_note(supported).map_or_else(
        || crate::system_words::on("Recordings keep everything a terminal prints, including secrets you display, in plain text on this PC. Pause one terminal from its pane menu.", "Recordings keep everything a terminal prints, including secrets you display, in plain text on this Mac. Pause one terminal from its pane menu.").to_string(),
        str::to_string,
    );
    let count = app.panel.recordings.entries.as_ref().map_or(0, |entries| {
        entries.iter().filter(|entry| !entry.live).count()
    });
    let usage = match &app.panel.recordings.stats {
        Some(stats) => format!(
            "{} {} using {}.",
            stats.count,
            if stats.count == 1 {
                "recording"
            } else {
                "recordings"
            },
            crate::recordings::size_text(stats.bytes)
        ),
        None => "Checking saved recordings…".into(),
    };
    let delete = (count > 0).then_some(Msg::AskDeleteAllRecordings);
    let buttons = row![
        ui::btn(look, Kind::DangerQuiet, "Delete all…").on_press_maybe(delete),
        ui::btn(look, Kind::Default, "Open recordings folder").on_press(Msg::OpenRecordingsFolder),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let [keep, size] = behaviour::limits(app, look);
    vec![
        toggle(
            look,
            "Record sessions",
            Some(hint),
            on,
            supported.then_some(Msg::SetRecordSessions(!on)),
        )
        .icon(icons::CIRCLE),
        keep,
        size,
        line(
            look,
            "Saved recordings",
            Some(usage),
            buttons,
            Keys::press(Some(Msg::OpenRecordingsFolder)),
        )
        .icon(icons::PLAY),
    ]
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    vec![
        Block::Group("Search and clipboard", "", kept(app, look)),
        Block::Group(
            "Recordings",
            "Terminal sessions you can replay. Off by default.",
            recordings(app, look),
        ),
    ]
}
