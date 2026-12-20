//! Dawsha Native (preview): terminal panes for shells and coding agents, drawn from a supervisor
//! process that keeps sessions alive when this window closes.
#![windows_subsystem = "windows"]

use dawsha_desktop::app::{autostart_indexes, load_settings, update, App, Msg};
use dawsha_desktop::link::Link;
use dawsha_desktop::view::view;
use iced::{keyboard, time, window, Size, Subscription, Task};
use std::time::Duration;

fn boot() -> (App, Task<Msg>) {
    let (settings, warnings) = load_settings();
    let (link, mut status) = match Link::open() {
        Ok(link) => (Some(link), String::new()),
        Err(e) => (None, format!("Could not reach the session supervisor: {e}")),
    };
    if status.is_empty() {
        status = warnings
            .iter()
            .map(|w| format!("settings.json: {w}."))
            .collect::<Vec<_>>()
            .join(" ");
    }
    #[cfg(windows)]
    if let Err(e) = dawsha_desktop::tray::install() {
        if status.is_empty() {
            status = e;
        }
    }
    let pending = std::env::var("DAWSHA_NATIVE_AUTOSTART")
        .map(|l| autostart_indexes(&l))
        .unwrap_or_default();
    let mut starts = Vec::new();
    // DAWSHA_NATIVE_PANEL=accounts|usage|skills|session opens the side panel on that tab at start
    // (for screenshots and demos).
    if let Some(tab) = std::env::var("DAWSHA_NATIVE_PANEL")
        .ok()
        .and_then(|t| dawsha_desktop::panel::PanelTab::from_name(&t))
    {
        starts.push(Msg::TogglePanel);
        starts.push(Msg::SelectTab(tab));
    }
    (
        {
            let mut app = App::new(link, status, settings);
            app.pending_autostart = pending;
            app
        },
        Task::batch(starts.into_iter().map(Task::done)),
    )
}

fn subscription(_: &App) -> Subscription<Msg> {
    Subscription::batch([
        time::every(Duration::from_millis(16)).map(|_| Msg::Tick),
        keyboard::listen().map(Msg::Key),
        window::resize_events().map(|(_, size)| Msg::Resized(size)),
        window::events().filter_map(|(_, event)| match event {
            window::Event::Focused => Some(Msg::WindowFocus(true)),
            window::Event::Unfocused => Some(Msg::WindowFocus(false)),
            _ => None,
        }),
    ])
}

fn main() -> iced::Result {
    iced::application(boot, update, view)
        .subscription(subscription)
        .title("Dawsha Native (preview)")
        .window_size(Size::new(1280.0, 800.0))
        .theme(|app: &App| match app.settings.theme {
            dawsha_desktop::settings::Theme::Dark => iced::Theme::Dark,
            dawsha_desktop::settings::Theme::Light => iced::Theme::Light,
        })
        .run()
}
