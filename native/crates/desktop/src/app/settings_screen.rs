//! The Settings screen's own state: the search, the row the keyboard is on, and its messages.

use super::{update, App, Layout, Msg, SettingsSection};
use crate::app::settings_typed::{LocalModels, MoreMsg, TypedRows};
use crate::appearance::{Appearance, FrameStyle, PaneStyle, RailIcons};
use crate::sessions_prefs::GridStyle;
use crate::settings::{Accent, Theme};
use crate::view::settings::{
    first_found, first_match, focus_id, menu_id, open_tab_id, row_keys, scroll_id,
};
use dawsha_http::agent::AgentAccess;
use dawsha_system::CloseBehavior;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

/// How far one arrow press moves a slider.
const DIM_STEP: u8 = 5;

/// What the Settings screen holds while it is open.
#[derive(Debug, Default)]
pub struct SettingsScreen {
    /// The text of "Find in Settings".
    pub query: String,
    /// The row the keyboard is on; `None` while it is on the section menu.
    pub focus: Option<usize>,
    /// Why the last change was not saved.
    pub error: Option<String>,
    /// Whether the refresh interval menu is open.
    pub refresh_menu: bool,
    /// What is open or half typed on the HTTP page.
    pub http: HttpPage,
    /// The typed rows of General, Terminal, History and Agents.
    pub typed: TypedRows,
    /// What the local model servers hold, on the Agents page.
    pub local_models: LocalModels,
    /// Which side of the Lantern family's cards shows while another theme is in use.
    pub family_light: Option<bool>,
    /// The groups of the menu that are folded, by name.
    pub folded: Vec<&'static str>,
    /// The group folded or unfolded last, and when.
    pub fold_since: Option<(&'static str, std::time::Instant)>,
    /// Whether the page asks before it goes back to its defaults.
    pub reset_ask: bool,
}

/// The open menu and the typed numbers of Settings > HTTP.
#[derive(Debug, Clone, Default)]
pub struct HttpPage {
    pub menu: Option<HttpMenu>,
    pub history: Option<String>,
    pub cap: Option<String>,
}

/// A menu of Settings > HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMenu {
    Access,
    Trust,
}

/// A change on Settings > HTTP.
#[derive(Debug, Clone)]
pub enum HttpSetting {
    Menu(Option<HttpMenu>),
    Access(AgentAccess),
    Trust(String),
    Untrust(String),
    History(String),
    Cap(String),
    /// Enter in a number field: keep it within range.
    Commit,
}

const HISTORY_RANGE: (usize, usize) = (10, 5000);
const CAP_RANGE: (usize, usize) = (1, 100);
pub(crate) const MEGABYTE: usize = 1024 * 1024;

fn http(app: &mut App, change: HttpSetting) {
    let within = |text: &str, (min, max): (usize, usize)| {
        text.trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (min..=max).contains(n))
    };
    match change {
        HttpSetting::Menu(menu) => app.settings_screen.http.menu = menu,
        HttpSetting::Access(access) => {
            app.settings_screen.http.menu = None;
            super::change_settings(app, |s| s.http.access = access);
        }
        HttpSetting::Trust(id) => {
            app.settings_screen.http.menu = None;
            super::change_settings(app, |s| {
                if !s.http.trusted.contains(&id) {
                    s.http.trusted.push(id);
                }
            });
        }
        HttpSetting::Untrust(id) => {
            super::change_settings(app, |s| s.http.trusted.retain(|item| item != &id));
        }
        HttpSetting::History(text) => {
            if let Some(limit) = within(&text, HISTORY_RANGE) {
                super::change_settings(app, |s| s.http.history_limit = limit);
            }
            app.settings_screen.http.history = Some(text);
        }
        HttpSetting::Cap(text) => {
            if let Some(cap) = within(&text, CAP_RANGE) {
                super::change_settings(app, |s| s.http.body_cap = cap * MEGABYTE);
            }
            app.settings_screen.http.cap = Some(text);
        }
        HttpSetting::Commit => {
            let typed = |text: Option<String>| text.and_then(|t| t.trim().parse::<usize>().ok());
            if let Some(limit) = typed(app.settings_screen.http.history.take()) {
                let limit = limit.clamp(HISTORY_RANGE.0, HISTORY_RANGE.1);
                super::change_settings(app, |s| s.http.history_limit = limit);
            }
            if let Some(cap) = typed(app.settings_screen.http.cap.take()) {
                let cap = cap.clamp(CAP_RANGE.0, CAP_RANGE.1);
                super::change_settings(app, |s| s.http.body_cap = cap * MEGABYTE);
            }
        }
    }
}

/// Messages of the Settings screen.
#[derive(Debug, Clone)]
pub enum SettingsMsg {
    /// "Find in Settings" changed.
    Search(String),
    /// Enter in the search: put the keyboard on the first setting found.
    FindFirst,
    /// Fold or unfold a group of the menu.
    Fold(&'static str),
    /// Ask before the page goes back to its defaults.
    AskReset,
    CancelReset,
    ConfirmReset,
    /// Settings > HTTP.
    Http(HttpSetting),
    /// Put the theme and accent back to the defaults.
    ResetTheme,
    /// The layout Dawsha opens with.
    OpenLayout(Layout),
    /// How the grid arranges its sessions.
    GridStyle(GridStyle),
    /// Whether the picked session moves to the large spot.
    FocusMoves(bool),
    /// Whether sessions other than the focused one are dimmed.
    DimOthers(bool),
    /// What the window's close button does.
    CloseBehavior(CloseBehavior),
    /// Whether a finished to-do list is announced.
    TodoDone(bool),
    /// Whether a stuck to-do step is announced.
    TodoStuck(bool),
    /// Whether pull requests of open sessions are checked.
    WatchPulls(bool),
    /// Whether quiet sessions with an ended pull request are grouped in Finished.
    TidyFinished(bool),
    SharedFile(bool),
    /// Whether installed builds look for new versions by themselves.
    AutoUpdateCheck(bool),
    /// Stable releases only, or pre-releases too.
    UpdateChannel(crate::update_check::Channel),
    /// Put `dawsha-native` on PATH, or take it off.
    CliOnPath(bool),
    /// Whether the global window-picture shortcut is on.
    SnapWindow(bool),
    /// Warm greys or the theme's own.
    WarmTone(bool),
    /// A Lantern colour or its glass switch.
    Lantern(crate::theme::lantern::Change),
    /// The Lantern family's Dark | Light switch.
    FamilyLight(bool),
    /// Put the typing cursor in a field.
    FocusId(&'static str),
    /// The rows kept in `settings_typed`.
    More(MoreMsg),
    /// Classic or Quiet panes.
    Panes(PaneStyle),
    /// Top bar or Sidebar frame.
    Frame(FrameStyle),
    /// How large the folded sidebar's project icons are.
    RailIcons(RailIcons),
    /// Whether the window buttons stand in Dawsha's bar.
    MergedTitleBar(bool),
    /// Quiet panes, Sidebar frame and Warm tone together, or back to Classic.
    DesktopStyle(bool),
    /// Whether a full-screen terminal stops at 120 columns.
    LimitLines(bool),
    /// How much room each terminal row gets.
    TerminalRows(crate::settings_terminal::RowSpace),
    /// Whether inline images are shown in the terminal.
    Images(bool),
    /// Whether the Reading view opens on scrolling far back.
    ReadingOnScroll(bool),
    /// Whether programming symbols join in the terminal.
    Ligatures(bool),
    /// Whether tag words take their tag's colour.
    TagColours(bool),
    /// Whether the sidebar is folded to its rail.
    SidebarCollapsed(bool),
    /// Move the picture's dim by one step up or down.
    NudgeDim(bool),
    /// Move the picture's blur by one step up or down.
    NudgeBlur(bool),
    /// Open or close the refresh interval menu.
    RefreshMenu(bool),
    /// Pick a refresh interval from the menu.
    Refresh(u64),
}

pub(super) fn apply(app: &mut App, message: SettingsMsg) -> Task<Msg> {
    match message {
        SettingsMsg::Search(query) => return search(app, query),
        SettingsMsg::FindFirst => return find_first(app),
        SettingsMsg::Fold(group) => {
            let screen = &mut app.settings_screen;
            match screen.folded.iter().position(|name| *name == group) {
                Some(at) => {
                    screen.folded.remove(at);
                }
                None => screen.folded.push(group),
            }
            screen.fold_since = Some((group, std::time::Instant::now()));
        }
        SettingsMsg::AskReset => app.settings_screen.reset_ask = true,
        SettingsMsg::CancelReset => app.settings_screen.reset_ask = false,
        SettingsMsg::ConfirmReset => {
            app.settings_screen.reset_ask = false;
            app.settings_screen.focus = None;
            return super::settings_reset::reset(app);
        }
        SettingsMsg::ResetTheme => super::change_settings(app, |s| {
            s.theme = Theme::GridDark;
            s.accent = Accent::Emerald;
            s.theme_accent.clear();
        }),
        SettingsMsg::OpenLayout(layout) => {
            super::change_settings(app, |s| s.sessions.layout = layout)
        }
        SettingsMsg::GridStyle(style) => {
            super::change_settings(app, |s| s.sessions.grid_style = style)
        }
        SettingsMsg::FocusMoves(on) => {
            super::change_settings(app, |s| s.sessions.focus_moves_selected = on)
        }
        SettingsMsg::CloseBehavior(choice) => {
            super::change_settings(app, |s| s.close_behavior = choice);
            return super::windows::refresh_login_entry(app);
        }
        SettingsMsg::TodoDone(on) => super::change_settings(app, |s| s.notify_todo_done = on),
        SettingsMsg::TodoStuck(on) => super::change_settings(app, |s| s.notify_todo_stuck = on),
        SettingsMsg::WatchPulls(on) => super::change_settings(app, |s| s.watch_pull_requests = on),
        SettingsMsg::TidyFinished(on) => {
            super::change_settings(app, |s| s.tidy_finished_sessions = on)
        }
        SettingsMsg::SharedFile(on) => super::change_settings(app, |s| s.warn_shared_file = on),
        SettingsMsg::AutoUpdateCheck(on) => {
            super::change_settings(app, |s| s.auto_update_check = on)
        }
        SettingsMsg::UpdateChannel(channel) => return super::update::set_channel(app, channel),
        SettingsMsg::CliOnPath(on) => match crate::cli_path::set(on) {
            Ok(state) => {
                app.checks.cli += 1;
                app.cli_on_path = Some(state);
                app.settings_screen.error = None;
            }
            Err(error) => app.settings_screen.error = Some(error),
        },
        SettingsMsg::SnapWindow(on) => {
            app.keyboard.settings.notice = None;
            super::change_settings(app, |s| s.snap_window = on)
        }
        SettingsMsg::WarmTone(on) => super::change_settings(app, |s| s.warm_tone = on),
        SettingsMsg::Lantern(change) => super::change_settings(app, |s| {
            let member = crate::theme::lantern::Member::of(s.theme);
            s.lantern = crate::theme::lantern::changed(s.lantern, member, change)
        }),
        SettingsMsg::FamilyLight(light) => {
            app.settings_screen.family_light = Some(light);
            if app.settings.theme.is_lantern() {
                let member = crate::theme::lantern::Member::of(app.settings.theme);
                super::change_settings(app, |s| s.theme = member.theme(light));
            }
        }
        SettingsMsg::FocusId(id) => return iced::widget::operation::focus(id),
        SettingsMsg::More(message) => return super::settings_typed::update(app, message),
        SettingsMsg::Panes(panes) => {
            super::change_settings(app, |s| s.appearance.panes = panes);
            super::quiet::sync(app);
            super::panes::resize_all(app);
        }
        SettingsMsg::Frame(frame) => {
            super::change_settings(app, |s| s.appearance.frame = frame);
            super::panes::resize_all(app);
        }
        SettingsMsg::RailIcons(size) => super::change_settings(app, |s| s.rail_icons = size),
        SettingsMsg::MergedTitleBar(on) => super::change_settings(app, |s| s.merged_title_bar = on),
        SettingsMsg::DesktopStyle(on) => {
            super::change_settings(app, |s| {
                s.appearance = if on {
                    Appearance::DESKTOP
                } else {
                    Appearance::default()
                };
                s.warm_tone = on;
            });
            super::quiet::sync(app);
            super::panes::resize_all(app);
        }
        SettingsMsg::LimitLines(on) => {
            super::change_settings(app, |s| s.terminal_text.limit_line_length = on);
            super::panes::resize_all(app);
        }
        SettingsMsg::TerminalRows(rows) => {
            super::change_settings(app, |s| s.terminal_text.rows = rows)
        }
        SettingsMsg::Images(on) => {
            super::change_settings(app, |s| s.terminal_text.images = on);
            super::term_tools::sync(app);
        }
        SettingsMsg::ReadingOnScroll(on) => {
            super::change_settings(app, |s| s.terminal_text.reading_on_scroll = on)
        }
        SettingsMsg::Ligatures(on) => {
            super::change_settings(app, |s| s.terminal_text.ligatures = on)
        }
        SettingsMsg::TagColours(on) => {
            super::change_settings(app, |s| s.color_sessions_by_tag = on)
        }
        SettingsMsg::DimOthers(on) => super::change_settings(app, |s| s.sessions.dim_others = on),
        SettingsMsg::SidebarCollapsed(on) => {
            super::change_settings(app, |s| s.sidebar.collapsed = on)
        }
        SettingsMsg::NudgeDim(up) => {
            let next = nudge(app.settings.background_image.dim, up);
            let preview = update(app, Msg::PreviewBackgroundDim(next));
            return Task::batch([preview, update(app, Msg::ReleaseBackgroundDim)]);
        }
        SettingsMsg::NudgeBlur(up) => {
            let next = nudge(app.settings.background_image.blur, up);
            let preview = update(app, Msg::PreviewBackgroundBlur(next));
            return Task::batch([preview, update(app, Msg::ReleaseBackgroundBlur)]);
        }
        SettingsMsg::Http(change) => http(app, change),
        SettingsMsg::RefreshMenu(open) => app.settings_screen.refresh_menu = open,
        SettingsMsg::Refresh(minutes) => {
            app.settings_screen.refresh_menu = false;
            return update(app, Msg::SetDevopsRefresh(minutes));
        }
    }
    Task::none()
}

fn nudge(value: u8, up: bool) -> u8 {
    if up {
        value.saturating_add(DIM_STEP)
    } else {
        value.saturating_sub(DIM_STEP)
    }
}

/// Reads what the open section shows.
pub(super) fn entered(app: &mut App) -> Task<Msg> {
    app.settings_screen.typed = TypedRows::default();
    app.settings_screen.reset_ask = false;
    let open = app.settings_section;
    for (group, sections) in SettingsSection::GROUPS {
        if sections.contains(&open) {
            app.settings_screen.folded.retain(|name| *name != group);
        }
    }
    let checks = super::folders::section_checks(app);
    let read = match app.settings_section {
        SettingsSection::Accounts => {
            super::panel::accounts_read(app);
            Task::none()
        }
        SettingsSection::History => super::recordings::read_recordings(app),
        SettingsSection::Agents => super::settings_typed::check_local(app),
        SettingsSection::AgentStatus => super::skills::skills_read(app),
        // The trusted environments are shown by name, and Clear acts on the open workspace.
        SettingsSection::Http => super::http::update(app, super::http::HttpMsg::Load),
        _ => Task::none(),
    };
    Task::batch([checks, read, show(menu_id(), open_tab_id())])
}

/// Opens the data folder in the file explorer.
pub(super) fn open_data_folder() -> Task<Msg> {
    crate::work::perform(
        async move {
            std::process::Command::new(if cfg!(target_os = "macos") {
                "open"
            } else {
                "explorer.exe"
            })
            .arg(dawsha_supervisor::paths::data_dir())
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Could not open the data folder: {error}"))
        },
        Msg::Notified,
    )
}

/// Keeps the open section on one that matches what was typed.
fn search(app: &mut App, query: String) -> Task<Msg> {
    let next = first_match(&query, app.settings_section);
    app.settings_screen.query = query;
    app.settings_screen.focus = None;
    match next {
        Some(section) => update(app, Msg::SettingsSectionChanged(section)),
        None => Task::none(),
    }
}

/// Moves the keyboard from the search to the first setting it found.
fn find_first(app: &mut App) -> Task<Msg> {
    let Some(row) = first_found(app) else {
        return Task::none();
    };
    app.settings_screen.focus = Some(row);
    Task::batch([crate::ui::focus_nav::leave(), show(scroll_id(), focus_id())])
}

/// The keys of the Settings screen: Tab and the arrows move, Enter and Space act, Escape backs out.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    // Typing a name or a note in the sidebar sends every key here too; Space must not flip a setting.
    let typing = app.sidebar.care.renaming.is_some()
        || app.sidebar.care.dialog.is_some()
        || app.sidebar.project_care.dialog.is_some();
    if !app.show_settings || typing {
        return None;
    }
    let keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    let task = match named {
        Named::Escape => escape(app),
        Named::Tab => step(app, !modifiers.shift()),
        Named::ArrowDown | Named::ArrowUp => {
            let down = *named == Named::ArrowDown;
            if app.settings_screen.focus.is_some() {
                step(app, down)
            } else {
                neighbour(app, down)
            }
        }
        Named::Home | Named::End if app.settings_screen.focus.is_none() => {
            let section = if *named == Named::Home {
                SettingsSection::ALL.first()
            } else {
                SettingsSection::ALL.last()
            };
            match section {
                Some(section) => update(app, Msg::SettingsSectionChanged(*section)),
                None => Task::none(),
            }
        }
        Named::Enter | Named::Space | Named::ArrowLeft | Named::ArrowRight => {
            let at = app.settings_screen.focus?;
            let keys = row_keys(app).into_iter().nth(at)?;
            let message = match named {
                Named::ArrowLeft => keys.back,
                Named::ArrowRight => keys.next,
                _ => keys.activate,
            };
            match message {
                Some(message) => update(app, message),
                None => Task::none(),
            }
        }
        _ => return None,
    };
    Some(task)
}

fn escape(app: &mut App) -> Task<Msg> {
    if app.settings_screen.http.menu.is_some() {
        app.settings_screen.http.menu = None;
    } else if app.panel.accounts.account_menu.is_some() {
        app.panel.accounts.account_menu = None;
    } else if app.connected_accounts.menu_for.is_some() {
        app.connected_accounts.menu_for = None;
    } else if app.settings_screen.refresh_menu {
        app.settings_screen.refresh_menu = false;
    } else if !app.settings_screen.query.is_empty() {
        app.settings_screen.query.clear();
    } else if app.settings_screen.focus.is_some() {
        app.settings_screen.focus = None;
    } else {
        return update(app, Msg::ToggleSettings);
    }
    Task::none()
}

fn neighbour(app: &mut App, forward: bool) -> Task<Msg> {
    let all = SettingsSection::ALL;
    let at = all
        .iter()
        .position(|section| *section == app.settings_section)
        .unwrap_or(0);
    let next = (at + if forward { 1 } else { all.len() - 1 }) % all.len();
    update(app, Msg::SettingsSectionChanged(all[next]))
}

/// Moves the keyboard's row; past either end it goes back to the menu.
fn step(app: &mut App, forward: bool) -> Task<Msg> {
    let count = row_keys(app).len();
    app.settings_screen.focus = match (app.settings_screen.focus, forward) {
        (None, true) => (count > 0).then_some(0),
        (None, false) => count.checked_sub(1),
        (Some(at), true) => (at + 1 < count).then_some(at + 1),
        (Some(at), false) => at.checked_sub(1),
    };
    if app.settings_screen.focus.is_none() {
        return to_top();
    }
    show(scroll_id(), focus_id())
}

/// Shows the start of the page.
pub(super) fn to_top() -> Task<Msg> {
    iced::widget::operation::scroll_to(
        scroll_id(),
        iced::widget::scrollable::AbsoluteOffset {
            x: None,
            y: Some(0.0),
        },
    )
}

/// Scrolls the region `scroll` until `target` shows in it.
fn show(scroll: iced::widget::Id, target: iced::widget::Id) -> Task<Msg> {
    let find = crate::ui::reveal::Reveal::new(scroll.clone(), target);
    iced::advanced::widget::operate(find).then(move |y| {
        iced::widget::operation::scroll_to(
            scroll.clone(),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
}
