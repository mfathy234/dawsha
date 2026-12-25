//! Settings > General.

use super::behaviour;
use super::{action, choice, line, subhead, toggle, Block, Item, Keys};
use crate::app::palette::chats::SearchMsg;
use crate::app::palette::CommandMsg;
use crate::app::saved_prompts::SavedMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::MoreMsg;
use crate::app::shortcut_settings::{rows, PALETTE_ID};
use crate::app::{App, Msg};
use crate::recordings::{link_records, unavailable_note};
use crate::saved_prompts::one_line;
use crate::shortcuts::format_shortcut;
use crate::startup::StartupState;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_system::CloseBehavior;
use iced::widget::row;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

fn closing<'a>(app: &App, look: &Look) -> Item<'a> {
    let current = app.settings.close_behavior;
    let option = |label, choice| {
        (
            label,
            current == choice,
            send(SettingsMsg::CloseBehavior(choice)),
        )
    };
    let mut options = vec![option("Quit Dawsha", CloseBehavior::Quit)];
    if app.tray_ready {
        options.push(option("Keep in tray", CloseBehavior::Tray));
    }
    let hint = if current == CloseBehavior::Tray {
        "Agents keep running. Show Dawsha from the tray icon to come back."
    } else {
        "Closing the window quits Dawsha and its sessions."
    };
    choice(
        look,
        "When I close the window",
        Some(hint.into()),
        options,
        true,
    )
}

fn startup<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let title = "Start Dawsha when you sign in";
    match app.startup {
        Some(StartupState {
            supported: true,
            enabled,
        }) => {
            let mut rows = vec![toggle(
                look,
                title,
                None,
                enabled,
                Some(Msg::SetStartWithWindows(!enabled)),
            )];
            if app.settings.close_behavior == CloseBehavior::Tray {
                rows.push(toggle(
                    look,
                    "Start hidden in the tray",
                    Some(
                        "Keep the main window out of the way when Dawsha starts at sign-in.".into(),
                    ),
                    app.settings.start_hidden,
                    enabled.then_some(Msg::SetStartHidden(!app.settings.start_hidden)),
                ));
            }
            rows
        }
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

fn command_line<'a>(app: &App, look: &Look) -> Item<'a> {
    let title = "dawsha-native command in terminals";
    let on = app.cli_on_path == Some(true);
    let hint = match app.cli_on_path {
        Some(_) => "Adds it to your PATH. New terminals see it. The dawsha command is not changed.",
        None => "Available in the installed app.",
    };
    toggle(
        look,
        title,
        Some(hint.into()),
        on,
        app.cli_on_path.map(|_| send(SettingsMsg::CliOnPath(!on))),
    )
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
        binding.as_deref().unwrap_or_default(),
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

fn saved<'a>(app: &'a App, look: &Look) -> Vec<Item<'a>> {
    let prompts = &app.settings.saved_prompts;
    let hint = if prompts.is_empty() {
        "None yet. In a chat, type your prompt, put /save in front of it and pick Save."
    } else {
        "Pick one from the / list in a chat to insert it."
    };
    let mut items = vec![line(
        look,
        "Saved prompts",
        Some(hint.into()),
        row![],
        Keys::default(),
    )];
    for prompt in prompts {
        let rename = Msg::Saved(SavedMsg::AskRename(prompt.id.clone()));
        let delete = Msg::Saved(SavedMsg::AskDelete(prompt.id.clone()));
        let buttons = row![
            ui::btn(look, Kind::Ghost, "Rename").on_press(rename.clone()),
            ui::btn(look, Kind::Ghost, "Delete").on_press(delete.clone()),
        ]
        .spacing(ui::tokens::SP2);
        let keys = Keys {
            activate: Some(rename),
            back: None,
            next: Some(delete),
        };
        items.push(line(
            look,
            ui::fit_text(&prompt.name, 52),
            Some(ui::fit_text(&one_line(&prompt.text), 64)),
            buttons,
            keys,
        ));
    }
    items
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
    let [keep, size] = behaviour::limits(app, look);
    vec![
        subhead(look, "Recordings", None),
        toggle(
            look,
            "Search your chats",
            Some(
                "Keeps an index of your messages and the agents' answers on this PC. Turning it off deletes it."
                    .to_string(),
            ),
            app.settings.chat_search,
            Some(Msg::Commands(CommandMsg::Chats(SearchMsg::Enable(
                !app.settings.chat_search,
            )))),
        ),
        toggle(
            look,
            "Record sessions",
            Some(hint),
            on,
            supported.then_some(Msg::SetRecordSessions(!on)),
        ),
        keep,
        size,
        line(
            look,
            "Saved recordings",
            Some(usage),
            buttons,
            Keys::press(Some(Msg::OpenRecordingsFolder)),
        ),
    ]
}

pub(super) fn blocks<'a>(app: &'a App, look: &Look) -> Vec<Block<'a>> {
    let s = &app.settings;
    let mut items = vec![closing(app, look)];
    items.extend(startup(app, look));
    items.push(command_line(app, look));
    items.push(toggle(
        look,
        "Mini window",
        Some("Show the Mini window when Dawsha is minimized. A small window that follows your sessions.".into()),
        s.mini_on_minimize,
        Some(Msg::SetMiniOnMinimize(!s.mini_on_minimize)),
    ));
    items.push(behaviour::plantuml(app, look));
    items.push(palette_shortcut(app, look));
    items.push(toggle(
        look,
        "Sessions",
        Some("Dim sessions you're not working in. The focused one stays clear.".into()),
        s.sessions.dim_others,
        Some(send(SettingsMsg::DimOthers(!s.sessions.dim_others))),
    ));
    items.push(behaviour::live_activity(app, look));
    items.push(behaviour::density(app, look));
    items.push(behaviour::open_as(app, look));
    items.push(behaviour::relay_in_menu(app, look));
    items.push(toggle(
        look,
        "Ask before closing",
        Some("Ask before closing a session that is still running.".into()),
        s.confirm_close,
        Some(Msg::SetConfirmClose(!s.confirm_close)),
    ));
    items.push(behaviour::carry_on(app, look));
    items.push(behaviour::keep_awake(app, look));
    items.push(toggle(
        look,
        "Sidebar",
        Some("Start with the sidebar collapsed.".into()),
        s.sidebar.collapsed,
        Some(send(SettingsMsg::SidebarCollapsed(!s.sidebar.collapsed))),
    ));
    items.push(behaviour::recap(app, look));
    let limit = s.terminal_text.limit_line_length;
    items.push(toggle(
        look,
        "Line length",
        Some(
            "Limit line length in full screen: the terminal stays at 120 columns so long lines stay easy to read."
                .into(),
        ),
        limit,
        Some(send(SettingsMsg::LimitLines(!limit))),
    ));
    let images = s.terminal_text.images;
    items.push(toggle(
        look,
        "Show images in the terminal",
        Some("Display inline images; keep up to 32 MB per terminal.".into()),
        images,
        Some(send(SettingsMsg::Images(!images))),
    ));
    let reading = s.terminal_text.reading_on_scroll;
    items.push(toggle(
        look,
        "Reading view",
        Some("Open it when I scroll far back. It folds long output into one row per command. Ctrl+Alt+Shift+R opens it from the keyboard; Ctrl+Alt+R opens the session summary.".into()),
        reading,
        Some(send(SettingsMsg::ReadingOnScroll(!reading))),
    ));
    let ligatures = s.terminal_text.ligatures;
    items.push(toggle(
        look,
        "Font ligatures",
        Some("Join programming symbols in fonts that support ligatures.".into()),
        ligatures,
        Some(send(SettingsMsg::Ligatures(!ligatures))),
    ));
    items.push(behaviour::drawer_height(app, look));
    let all = s.show_all_ports;
    items.push(toggle(
        look,
        "Dev ports",
        Some("Show system and background ports".into()),
        all,
        Some(send(SettingsMsg::More(MoreMsg::ShowAllPorts(!all)))),
    ));
    items.push(action(
        look,
        "Getting started",
        Some("The setup guide: a project folder, your agents and a first session.".into()),
        "Getting started…",
        Some(send(SettingsMsg::More(MoreMsg::Guide(Some(None))))),
    ));
    items.extend(saved(app, look));
    items.push(toggle(
        look,
        "Tag colours",
        Some("Colour sessions by their tag (bug, feature, ...).".into()),
        s.color_sessions_by_tag,
        Some(send(SettingsMsg::TagColours(!s.color_sessions_by_tag))),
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
