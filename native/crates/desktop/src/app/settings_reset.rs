//! "Reset defaults" of a Settings page: what the page would put back, and putting it back.

use super::settings_typed::TypedRows;
use super::{change_settings, update, App, Msg, SettingsSection};
use crate::settings::Settings;
use iced::Task;

/// One setting of a page, as the question names it.
struct Part {
    name: &'static str,
    same: fn(&Settings, &Settings) -> bool,
    copy: fn(&mut Settings, &Settings),
}

macro_rules! part {
    ($name:literal: $($($field:ident).+),+) => {
        Part {
            name: $name,
            same: |a, b| $(a.$($field).+ == b.$($field).+)&&+,
            copy: |to, from| { $(to.$($field).+.clone_from(&from.$($field).+);)+ },
        }
    };
    ($windows:literal, $mac:literal: $($field:tt)+) => {
        Part {
            name: crate::system_words::on($windows, $mac),
            ..part!($windows: $($field)+)
        }
    };
}

const GENERAL: &[Part] = &[
    part!("Window close behavior": close_behavior),
    part!("Start hidden in the tray", "Start hidden in the menu bar": start_hidden),
    part!("Show mini window": mini_on_minimize),
    part!("Prevent sleep during agent activity": more.keep_awake),
    part!("PlantUML path": more.plantuml_jar_path),
    part!("Show system ports": show_all_ports),
];

const APPEARANCE: &[Part] = &[
    part!("Theme": theme),
    part!("Tone": warm_tone),
    part!("Accent": accent, theme_accent),
    part!("Lantern colours and glass": lantern),
    part!("Panes": appearance.panes),
    part!("Frame": appearance.frame),
    part!("Project icons in the folded sidebar": rail_icons),
    part!("Window buttons in Dawsha's bar": merged_title_bar),
    part!("Sidebar": sidebar.collapsed),
    part!("Font size": font_size),
    part!("Interface font": ui_font),
    part!("Code and terminal font": code_font),
    part!("Arabic font": arabic_font),
    part!("Background image": background_image),
    part!("Reduce motion": more.reduce_motion),
    part!("Companion": companion),
    part!("Tell me when something finishes": news.show, news.place),
    part!("Workshop view, look, scenery and light": workshop),
    Part {
        name: "Pages in the bar",
        same: |a, _| a.pages.is_as_first_run(),
        copy: |to, _| to.pages.back_to_first_run(),
    },
];

const NOTIFICATIONS: &[Part] = &[
    part!("Notifications": notify_needs),
    part!("Long shell commands": notify_long_commands),
    part!("To-do list done": notify_todo_done),
    part!("To-do step stuck": notify_todo_stuck),
    part!("Sound": notification_sound),
    part!("Warn me before a usage limit": warn_usage_limits),
    Part {
        name: "Catch-up",
        same: |a, b| a.home_layout.has("away") == b.home_layout.has("away"),
        copy: |to, from| {
            to.home_layout = if from.home_layout.has("away") {
                to.home_layout.with("away")
            } else {
                to.home_layout.without("away")
            };
        },
    },
    part!("Watch pull requests": watch_pull_requests),
];

const SESSIONS: &[Part] = &[
    part!("Open sessions as": more.chat_views),
    part!("New chat in the New session menu": more.relay_in_menu),
    part!("Layout when Dawsha opens": sessions.layout),
    part!("Sessions grid": sessions.grid_style),
    part!("Large session": sessions.focus_moves_selected),
    part!("Dim other sessions": sessions.dim_others),
    part!("Tag colours": color_sessions_by_tag),
    part!("Tidy finished sessions": tidy_finished_sessions),
    part!("Two agents, one file": warn_shared_file),
    part!("Record your day": record_day),
    part!("Recap": more.show_recap),
    part!("Live activity": more.live_activity_motion),
    part!("Compact rows": more.compact_inventory),
    part!("Ask before closing": confirm_close),
    part!("Carry on after a usage limit": more.carry_on_after_limit),
    part!("Keep panes whose folder is gone": agent_status.keep_missing_folders),
    part!("Keep layout snapshots": agent_status.layout_snapshots),
];

const TERMINAL: &[Part] = &[
    part!("Shell drawer height": more.shell_drawer_height),
    part!("Spacing": terminal_text.rows),
    part!("Limit line length": terminal_text.limit_line_length),
    part!("Reading view": terminal_text.reading_on_scroll),
    part!("Show images in the terminal": terminal_text.images),
    part!("Font ligatures": terminal_text.ligatures),
];

/// The settings `section` can put back; `None` for a page that has no reset.
fn parts(section: SettingsSection) -> Option<&'static [Part]> {
    match section {
        SettingsSection::General => Some(GENERAL),
        SettingsSection::Appearance => Some(APPEARANCE),
        SettingsSection::Notifications => Some(NOTIFICATIONS),
        SettingsSection::Sessions => Some(SESSIONS),
        SettingsSection::Terminal => Some(TERMINAL),
        _ => None,
    }
}

/// What a reset leaves as it is although it stands on the page.
pub fn left_alone(section: SettingsSection) -> Option<&'static str> {
    match section {
        SettingsSection::General => Some(crate::system_words::on(
            "Launch at startup and Terminal command stay as they are: they change Windows itself.",
            "Launch at startup and Terminal command stay as they are: they change macOS itself.",
        )),
        SettingsSection::Notifications => {
            Some("Session info and your highlight rules stay as they are.")
        }
        SettingsSection::Sessions => Some("Your saved prompts and layouts stay as they are."),
        _ => None,
    }
}

/// The names of the settings a reset of `section` would change; `None` for a page that has no reset.
pub fn changed(settings: &Settings, section: SettingsSection) -> Option<Vec<&'static str>> {
    let defaults = Settings::default();
    let names = parts(section)?
        .iter()
        .filter(|part| !(part.same)(settings, &defaults))
        .map(|part| part.name);
    Some(names.collect())
}

/// Puts the settings of `section` back in `settings`.
fn put_back(settings: &mut Settings, section: SettingsSection) {
    let defaults = Settings::default();
    for part in parts(section).unwrap_or_default() {
        (part.copy)(settings, &defaults);
    }
}

/// Puts the open page back to its defaults and lets everything that follows those settings catch up.
pub(super) fn reset(app: &mut App) -> Task<Msg> {
    let section = app.settings_section;
    app.settings_screen.error = None;
    change_settings(app, |settings| put_back(settings, section));
    // The save failed and the old settings are back.
    if app.settings_screen.error.is_some() {
        return Task::none();
    }
    app.settings_screen.typed = TypedRows::default();
    match section {
        SettingsSection::General => super::windows::refresh_login_entry(app),
        SettingsSection::Appearance => {
            app.background_load = None;
            app.background = None;
            app.background_error = None;
            super::quiet::sync(app);
            update(app, Msg::ResetFonts)
        }
        SettingsSection::Sessions => {
            super::quiet::sync(app);
            super::in_chat::sync_looks(app);
            Task::none()
        }
        SettingsSection::Terminal => {
            super::term_tools::sync(app);
            super::panes::resize_all(app);
            Task::none()
        }
        _ => Task::none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_bar::PagePrefs;

    /// The defaults of a first run, where only some pages stand in the bar.
    fn fresh() -> Settings {
        Settings {
            pages: PagePrefs::first_run(),
            ..Settings::default()
        }
    }

    #[test]
    fn a_first_run_has_nothing_to_reset() {
        for section in SettingsSection::ALL {
            assert!(changed(&fresh(), section).unwrap_or_default().is_empty());
        }
    }

    #[test]
    fn a_reset_puts_back_its_own_page_and_nothing_else() {
        let mut settings = fresh();
        settings.show_all_ports = true;
        settings.more.plantuml_jar_path = "C:\\tools\\plantuml.jar".into();
        settings.font_size = 20.0;
        settings.notify_needs = false;
        settings.more.show_recap = false;
        settings.terminal_text.ligatures = true;
        // What no reset may touch.
        settings.highlights.enabled = false;
        settings.record_sessions = true;
        settings.remote_pin_email = "someone@example.com".into();
        settings.full_access.set(crate::pane::Kind::Claude, true);
        settings.more.recording_limits.keep_days = Some(3);
        settings.more.agy_path = "C:\\tools\\agy.exe".into();
        for (section, names) in [
            (
                SettingsSection::General,
                vec!["PlantUML path", "Show system ports"],
            ),
            (SettingsSection::Appearance, vec!["Font size"]),
            (SettingsSection::Notifications, vec!["Notifications"]),
            (SettingsSection::Sessions, vec!["Recap"]),
            (SettingsSection::Terminal, vec!["Font ligatures"]),
        ] {
            assert_eq!(changed(&settings, section), Some(names));
            let others: Vec<_> = SettingsSection::ALL
                .into_iter()
                .filter(|other| *other != section)
                .map(|other| changed(&settings, other))
                .collect();
            put_back(&mut settings, section);
            assert_eq!(changed(&settings, section), Some(Vec::new()));
            let after: Vec<_> = SettingsSection::ALL
                .into_iter()
                .filter(|other| *other != section)
                .map(|other| changed(&settings, other))
                .collect();
            assert_eq!(others, after, "{section:?} changed another page");
        }
        let mut kept = fresh();
        kept.highlights.enabled = false;
        kept.record_sessions = true;
        kept.remote_pin_email = "someone@example.com".into();
        kept.full_access.set(crate::pane::Kind::Claude, true);
        kept.more.recording_limits.keep_days = Some(3);
        kept.more.agy_path = "C:\\tools\\agy.exe".into();
        assert!(settings == kept, "a reset touched what is not on its page");
    }
}
