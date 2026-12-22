//! Settings > General.

use super::{line, subhead, toggle, Block, Item, Keys};
use crate::app::palette::CommandMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::shortcut_settings::{rows, PALETTE_ID};
use crate::app::{App, Msg};
use crate::recordings::{link_records, unavailable_note};
use crate::shortcuts::format_shortcut;
use crate::startup::StartupState;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::row;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

fn startup<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let title = "Start Dawsha when you sign in";
    match app.startup {
        Some(StartupState {
            supported: true,
            enabled,
        }) => vec![
            toggle(
                look,
                title,
                Some("Start Dawsha when you sign in.".into()),
                enabled,
                Some(Msg::SetStartWithWindows(!enabled)),
            ),
            toggle(
                look,
                "Start hidden in the tray",
                Some("Keep the main window out of the way when Dawsha starts at sign-in.".into()),
                app.settings.start_hidden,
                enabled.then_some(Msg::SetStartHidden(!app.settings.start_hidden)),
            ),
        ],
        Some(_) => vec![toggle(
            look,
            title,
            Some("Available in the installed app.".into()),
            false,
            None,
        )],
        None => vec![line(
            look,
            title,
            None,
            ui::loading(look, "Checking…"),
            Keys::default(),
        )],
    }
}

fn palette_shortcut<'a>(app: &App, look: &Look) -> Item<'a> {
    let state = &app.keyboard.settings;
    let recording = state.recording.as_deref() == Some(PALETTE_ID);
    let binding = rows(app)
        .into_iter()
        .find(|row| row.id == PALETTE_ID)
        .and_then(|row| row.keys.first().map(format_shortcut));
    let shown = if recording {
        ui::line(look, Role::Secondary, Ink::Accent, "Press keys…").into()
    } else {
        match &binding {
            Some(text) => ui::palette::keycaps(look, text),
            None => ui::line(look, Role::Secondary, Ink::Text3, "Not set").into(),
        }
    };
    let record = Msg::Commands(CommandMsg::Record(PALETTE_ID.into()));
    let mut control = row![].spacing(ui::tokens::SP2);
    if app.settings.palette_shortcut != crate::shortcuts::DEFAULT_PALETTE_SHORTCUT {
        control = control.push(
            ui::btn(look, Kind::Ghost, "Reset")
                .on_press(Msg::Commands(CommandMsg::Reset(PALETTE_ID.into()))),
        );
    }
    control = control.push(ui::palette::key_button(
        look,
        shown,
        recording,
        record.clone(),
    ));
    let mut hint =
        "Ctrl or Alt plus a key, such as Ctrl+K or Alt+Space. Ctrl+Shift+P always works too."
            .to_string();
    if let Some((_, reason)) = state.notice.as_ref().filter(|(id, _)| id == PALETTE_ID) {
        hint = (*reason).to_string();
    }
    line(
        look,
        "Command palette shortcut",
        Some(hint),
        control.align_y(iced::Alignment::Center),
        Keys::press(Some(record)),
    )
}

fn recordings<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let on = app.settings.record_sessions;
    let supported = link_records(app.link.as_ref());
    let hint = unavailable_note(supported).map_or_else(
        || "Off by default. Recordings keep everything a terminal prints, including secrets you display, in plain text on this PC. Pause one terminal from its pane menu.".to_string(),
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
        ui::btn(look, Kind::Default, "Open recordings folder").on_press(Msg::OpenRecordingsFolder),
        ui::btn(look, Kind::DangerQuiet, "Delete all…").on_press_maybe(delete),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    vec![
        subhead(look, "Recordings", None),
        toggle(
            look,
            "Record sessions",
            Some(hint),
            on,
            supported.then_some(Msg::SetRecordSessions(!on)),
        ),
        line(
            look,
            "Saved recordings",
            Some(usage),
            buttons,
            Keys::press(Some(Msg::OpenRecordingsFolder)),
        ),
    ]
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let s = &app.settings;
    let mut items = startup(app, look);
    items.push(palette_shortcut(app, look));
    items.push(toggle(
        look,
        "Sessions",
        Some("Dim sessions you're not working in. The focused one stays clear.".into()),
        s.sessions.dim_others,
        Some(send(SettingsMsg::DimOthers(!s.sessions.dim_others))),
    ));
    items.push(toggle(
        look,
        "Ask before closing",
        Some("Ask before closing a session that is still running.".into()),
        s.confirm_close,
        Some(Msg::SetConfirmClose(!s.confirm_close)),
    ));
    items.push(toggle(
        look,
        "Sidebar",
        Some("Start with the sidebar collapsed.".into()),
        s.sidebar.collapsed,
        Some(send(SettingsMsg::SidebarCollapsed(!s.sidebar.collapsed))),
    ));
    items.push(toggle(
        look,
        "Clipboard history",
        Some("Keep text I copy in Dawsha. Anything that looks like a token, key or password is never kept.".into()),
        s.clipboard_history,
        Some(Msg::SetClipboardHistory(!s.clipboard_history)),
    ));
    let shell = s
        .shell
        .clone()
        .unwrap_or_else(|| "PowerShell (default)".into());
    items.push(line(
        look,
        "Shell",
        None,
        ui::t(look, Role::Secondary, shell),
        Keys::default(),
    ));
    items.extend(recordings(app, look));
    vec![Block::Panel(items)]
}
