//! Settings > General.

use super::behaviour;
use super::{choice, line, toggle, Block, Item, Keys};
use crate::app::palette::CommandMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::MoreMsg;
use crate::app::shortcut_settings::SNAP_ID;
use crate::app::{App, Msg};
use crate::startup::StartupState;
use crate::ui::{self, icons, Kind, Look};
use dawsha_system::CloseBehavior;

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
        options.push(option(
            crate::system_words::on("Keep in tray", "Keep in menu bar"),
            CloseBehavior::Tray,
        ));
    }
    let hint = if current == CloseBehavior::Tray {
        crate::system_words::on(
            "Agents keep running in the background. Open Dawsha again from its tray icon.",
            "Agents keep running in the background. Open Dawsha again from its menu bar icon.",
        )
    } else {
        "Closing the window ends all active sessions."
    };
    choice(
        look,
        "Window close behavior",
        Some(hint.into()),
        options,
        true,
    )
    .icon(icons::WINDOW)
    .also("When I close the window")
}

fn startup<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let title = "Launch at startup";
    match app.startup {
        Some(StartupState {
            supported: true,
            enabled,
        }) => {
            let mut rows = vec![toggle(
                look,
                title,
                Some("Open Dawsha when you sign in.".into()),
                enabled,
                Some(Msg::SetStartWithWindows(!enabled)),
            )
            .icon(icons::POWER)
            .also("Start Dawsha when you sign in")];
            if app.settings.close_behavior == CloseBehavior::Tray {
                rows.push(
                    toggle(
                        look,
                        crate::system_words::on(
                            "Start hidden in the tray",
                            "Start hidden in the menu bar",
                        ),
                        Some("Keep the window out of the way when Dawsha opens at sign-in.".into()),
                        app.settings.start_hidden,
                        enabled.then_some(Msg::SetStartHidden(!app.settings.start_hidden)),
                    )
                    .icon(icons::EYE_OFF),
                );
            }
            rows
        }
        Some(_) => vec![toggle(
            look,
            title,
            Some("Available in the installed app.".into()),
            false,
            None,
        )
        .icon(icons::POWER)
        .also("Start Dawsha when you sign in")],
        None => vec![line(
            look,
            title,
            Some("Open Dawsha when you sign in.".into()),
            ui::loading(look, "Checking…"),
            Keys::default(),
        )
        .icon(icons::POWER)
        .also("Start Dawsha when you sign in")],
    }
}

fn command_line<'a>(app: &App, look: &Look) -> Item<'a> {
    let title = "Terminal command";
    let on = app.cli_on_path == Some(true);
    let hint = match app.cli_on_path {
        Some(_) => "Run dawsha-native from your terminal. New terminals see it.",
        None => "Available in the installed app.",
    };
    toggle(
        look,
        title,
        Some(hint.into()),
        on,
        app.cli_on_path.map(|_| send(SettingsMsg::CliOnPath(!on))),
    )
    .icon(icons::TERMINAL)
    .also("dawsha-native command in terminals")
}

/// The way into the setup guide: one card that is pressed as a whole.
fn guide<'a>(look: &Look) -> Item<'a> {
    let title = "Getting started";
    let hint = "The setup guide: a project folder, your agents and a first session.";
    let open = send(SettingsMsg::More(MoreMsg::Guide(Some(None))));
    let arrow = ui::icon_sized(icons::ARROW, ui::tokens::ICON_XL, look.p.text);
    let row = ui::pref_row(look, title, Some(hint.into()), arrow);
    let face = ui::card_row(
        look,
        ui::led_row(look, Some(icons::BOOK), row),
        open.clone(),
    );
    Item::new(
        super::words(title, Some(hint)),
        face,
        Keys::press(Some(open)),
    )
}

/// The shortcut of "Snap a window": a click records the next keys.
fn snap_shortcut<'a>(app: &App, look: &Look) -> Item<'a> {
    let keys = &app.keyboard.settings;
    let recording = keys.recording.as_deref() == Some(SNAP_ID);
    let refused = keys.notice.as_ref().filter(|(id, _)| id == SNAP_ID);
    let hint = refused.map_or("Works in every program.", |(_, why)| why);
    let shown = if recording {
        "Press keys…"
    } else {
        &crate::shortcuts::shown(&app.settings.snap_window_key)
    };
    let record = Msg::Commands(CommandMsg::Record(SNAP_ID.into()));
    let button = ui::btn(look, Kind::Default, shown.to_string()).on_press(record.clone());
    line(
        look,
        "Shortcut for a window picture",
        Some(crate::shortcuts::shown(hint)),
        button,
        Keys::press(Some(record)),
    )
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let s = &app.settings;
    let mut closing = vec![closing(app, look)];
    closing.extend(startup(app, look));
    closing.push(
        toggle(
            look,
            "Show mini window",
            Some("Follow active sessions while Dawsha is minimized.".into()),
            s.mini_on_minimize,
            Some(Msg::SetMiniOnMinimize(!s.mini_on_minimize)),
        )
        .icon(icons::MINI_WINDOW),
    );
    closing.push(behaviour::keep_awake(app, look));
    let snap_hint = crate::system_words::on("Press the shortcut in any program to put a picture of its window in your message. It is not sent, and it stays on this PC.", "Press the shortcut in any program to put a picture of its window in your message. It is not sent, and it stays on this Mac.");
    closing.push(
        toggle(
            look,
            "Snap a window",
            Some(snap_hint.into()),
            s.snap_window,
            Some(send(SettingsMsg::SnapWindow(!s.snap_window))),
        )
        .icon(icons::CAMERA),
    );
    closing.extend(s.snap_window.then(|| snap_shortcut(app, look)));
    let all = s.show_all_ports;
    vec![
        Block::Group("Startup & background", "", closing),
        Block::Group(
            "Developer tools",
            "",
            vec![
                command_line(app, look),
                behaviour::plantuml(app, look),
                toggle(
                    look,
                    "Show system ports",
                    Some("Include background services in the ports list.".into()),
                    all,
                    Some(send(SettingsMsg::More(MoreMsg::ShowAllPorts(!all)))),
                )
                .icon(icons::NETWORK)
                .also("Dev ports"),
            ],
        ),
        Block::Group("", "", vec![guide(look)]),
    ]
}
