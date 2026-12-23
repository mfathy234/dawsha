//! Drawing: the top bar, the session list, the pane grid and the dialogs, in Quiet Slate.

use crate::app::{confirm_name, App, Layout, Msg};
use crate::pane::Pane;
use crate::theme::{Palette, GAP, PANE_PAD};
use iced::widget::{center, column, container, mouse_area, row, stack};
use iced::{window, Element, Length, Padding};

pub(crate) use chat::under_corner as chat_under_corner;

/// The height of a compared pair's header and footer, as Dawsha 1's.
pub(crate) const COMPARE_HEAD: f32 = 40.0;
pub(crate) const COMPARE_FOOT: f32 = 48.0;

mod account_card;
mod agent_control;
mod ask_menu;
mod background;
mod branch_picker;
mod chat;
mod chat_ask;
mod chat_box;
mod chat_commit;
mod chat_dock;
mod chat_head;
mod chat_permission;
mod chat_picker;
mod chat_strip;
mod chat_thread;
mod chat_turns;
mod clips;
mod companion;
mod compare;
pub mod connected_accounts;
mod db;
pub mod delivery;
mod delivery_pr_tool;
mod delivery_review;
mod delivery_review_body;
mod delivery_review_diff;
mod dialogs;
mod dialogs_import;
mod dialogs_transfer;
mod drawer_commands;
mod files_bottom_panel;
mod files_breakpoints;
mod files_browser;
mod files_debug;
mod files_editor;
mod files_explorer;
mod files_finder;
mod files_menus;
mod files_nav;
mod files_pr_tab;
mod files_preview;
mod files_preview_diagram;
mod files_profiler;
mod files_profiler_chart;
mod files_profiler_heap;
mod files_profiler_results;
mod files_profiler_stage;
mod files_rail;
mod files_run_bar;
mod files_scm;
mod files_shell;
mod files_side;
mod files_side_tools;
mod files_status_bar;
mod files_testing;
mod files_timeline;
mod files_view;
mod files_viewer;
mod gallery;
mod home;
mod home_board;
mod home_day;
mod home_digest;
mod home_edit;
mod home_limits;
mod home_lists;
mod home_marks;
mod home_needs;
mod home_overview;
mod home_pip;
mod home_ports;
mod home_pr;
mod home_quiet;
mod home_scheduled;
mod home_tokens;
mod home_upnext;
mod html_view;
mod http;
mod http_approval;
mod http_code;
mod http_drawers;
mod http_environments;
pub mod http_geometry;
mod http_history;
mod http_mocks;
mod http_more_tabs;
mod http_projects;
mod http_request;
mod http_request_sections;
mod http_response;
mod http_run_results;
mod http_runner_page;
mod http_side;
mod http_support;
mod http_tabsbar;
mod http_tree;
mod http_variables;
mod in_chat;
#[cfg(test)]
mod layout_check;
pub(crate) mod layouts;
mod limits_menu;
mod mcp;
mod mcp_details;
mod mcp_form;
mod menus;
mod merge_back;
pub mod mini;
mod mini_detail;
mod mini_rows;
mod mini_start;
mod missions;
mod missions_details;
mod missions_lanes;
mod missions_tabs;
mod missions_wizard;
mod missions_wizard_plan;
mod missions_wizard_review;
mod notify_history;
mod pages;
pub(crate) mod palette;
mod pane_drawer;
mod pane_foot;
mod pane_head;
mod pane_menu;
mod pane_quiet;
mod pane_tabs;
mod pane_words;
mod panel;
mod pip_dialog;
mod pip_follow;
mod pip_note;
mod pip_over;
mod pr_watch;
pub(crate) mod presets;
mod release_notes;
mod replay;
mod restore;
mod resume;
mod resume_closed;
mod resume_preview;
mod rewind;
mod saved_prompts;
mod scheduled;
mod scheduled_dialogs;
mod scheduled_queue;
mod services;
mod services_containers;
mod services_logs;
mod services_perf;
mod services_perf_parts;
mod services_ports;
mod services_runs;
mod services_table;
mod services_toolbar;
mod session;
mod session_timeline;
mod sessions;
mod start_chat;
mod start_guide;
mod start_new;
mod start_tour;
mod stops;

/// The sessions board's cards by column, for the arrow keys.
pub(crate) fn board_columns(app: &crate::app::App) -> Vec<Vec<u64>> {
    sessions::board::columns(app)
}
// The merged-away `view/settings.rs` is still on disk until it is removed.
pub(crate) mod settings;
mod shortcut_settings;
pub mod shortcut_sheet;
mod sidebar;
mod skills;
pub mod team_board;
pub(crate) mod team_board_filters;
mod team_board_items;
mod team_board_notice;
mod team_board_pulls;
mod term_find_bar;
mod term_panels;
mod term_tools;
mod terminal;
mod terminal_arabic;
pub mod tools;
mod top_bar;
mod turn_dialogs;
mod whats_new;
mod when_done;
mod work;
mod work_rows;
mod work_sessions;
mod work_tickets;
mod worktrees;

use self::clips::{clip_dialog, clips_menu};
use self::companion::floating;
use self::dialogs::{
    account_dialog, add_account_dialog, bridge_dialog, confirm_dialog, go_back_dialog,
    recording_dialog, recordings_all_dialog, update_dialog,
};
use self::menus::{folder_menu, shell_history_menu};
use self::mini::mini_window;
use self::notify_history::{notes_clear_dialog, notes_menu};
use self::panel::panel;
use self::settings::settings_page;
use self::sidebar::sidebar;
use self::terminal::terminal_text;
use self::top_bar::{more_menu, new_session_menu, status_toast, top_bar};

/// The window `window`: the Mini window's contents for the Mini window, otherwise the main window.
pub fn view(app: &App, window: window::Id) -> Element<'_, Msg> {
    let p = crate::theme::palette_of(&app.settings);
    crate::ui::focus::set_ring(crate::ui::Look::new(p).focus);
    let shown = if Some(window) == app.mini_window {
        mini_window(app)
    } else {
        app.pip_seated.set(false);
        app.visible_now.replace(Some(app.work_out_visible()));
        let page = crate::ui::notice_clear(&app.notice_reach, main_view(app));
        app.visible_now.replace(None);
        page
    };
    crate::ui::ime::host(shown, Msg::ImeCommit)
}

/// Whether the Sidebar frame's row has anything to say away from the sessions.
pub(crate) fn frame_row_filled(app: &App) -> bool {
    app.waiting > 0
        || crate::updates::show_pill(&app.update)
        || (app.layout != Layout::Files && !top_bar::limits::usage(app).is_empty())
}

/// The page, with the Sidebar frame's slim row over it or over its tab row.
fn framed<'a>(app: &'a App, p: Palette, page: Element<'a, Msg>) -> Element<'a, Msg> {
    if !app.settings.appearance.framed() {
        return page;
    }
    let bar = top_bar::frame_bar(app, p);
    if app.top_height() > 0.0 {
        column![bar, page].width(Length::Fill).into()
    } else {
        stack![page, bar].width(Length::Fill).into()
    }
}

/// Everything drawn over the page, bottom first: menus, dialogs, pickers, notices and the palette.
fn overlays(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let mut cards = Vec::new();
    if pip_talks(app) {
        cards.extend(pip_over::intro_card(app, p).map(|card| pip_follow::follow(app, card)));
        cards.extend(
            pip_note::layer(app, p).map(|note| {
                crate::ui::seat_give_way(&app.pip_seated, pip_follow::follow(app, note))
            }),
        );
    }
    let mut layers = vec![one_layer(cards)];
    layers.extend(covering(app, p));
    layers
}

/// Several layers as one that is always there. A layer that comes and goes under an open dialog would otherwise move
/// the dialog in the list, and it would open a second time and lose what was typed.
fn one_layer(layers: Vec<Element<'_, Msg>>) -> Element<'_, Msg> {
    layers
        .into_iter()
        .fold(iced::widget::Stack::new(), iced::widget::Stack::push)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A notice in the bottom corner: Pip moves up over it. It waits while a menu is open, which it would cover.
fn notice<'a>(app: &App, toast: Element<'a, Msg>) -> Option<Element<'a, Msg>> {
    let menu = app.sidebar.menu.is_some() || app.show_view_menu || app.show_more || app.show_new;
    // An error stays until it is closed, so it must not stand on the page's own buttons.
    let raised =
        container(toast).padding(iced::Padding::ZERO.bottom(crate::app::pip_life::foot_room(app)));
    (!menu).then(|| crate::ui::notice_mark(&app.notice_reach, raised))
}

/// Whether Pip may put a card over the page.
fn pip_talks(app: &App) -> bool {
    app.settings.companion && app.recording_replay.is_none() && !app.show_settings
}

/// Every overlay a web page has to hide for. Pip's own cards are not here: a page only makes room for those.
fn covering(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    // The chat's own dialogs belong to the focused pane.
    app.select_focused_chat();
    let mut layers: Vec<Element<'_, Msg>> = Vec::new();
    if pip_talks(app) {
        layers.extend(pip_over::layers(app, p));
    }
    if app.layout == Layout::Home && !app.show_settings {
        layers.extend(home::undo_toast(app, p).and_then(|toast| notice(app, toast)));
    }
    if let Some(dialog) = project_settings_dialog(app, p) {
        layers.push(dialog);
    }
    if let Some(dialog) = pip_dialog::home_dialog(app, p) {
        layers.push(dialog);
    }
    if app.show_view_menu {
        layers.push(top_bar::view_menu(app, p));
    }
    layers.extend(pages::dialogs(app, p));
    layers.extend(chat_thread::overlays(app, p));
    layers.extend(sessions::overlays(app, p));
    if app.show_folders {
        layers.push(folder_menu(app, p));
    }
    if app.show_resume {
        layers.push(resume::picker(app, p));
    }
    if app.shell_history.open {
        layers.push(shell_history_menu(app, p));
    }
    if app.show_new {
        layers.push(new_session_menu(app, p));
    }
    layers.extend(start_new::layer(app, p));
    layers.extend(start_chat::layer(app, p));
    if let Some(ask) = app.ask.picking() {
        layers.push(ask_menu::ask_menu(app, ask, p));
    }
    if app.show_more {
        layers.push(more_menu(app, p));
    }
    if app.show_limits {
        layers.push(limits_menu::limits_menu(app, p));
    }
    if app.clips.open {
        layers.push(clips_menu(app, p));
    }
    if app.notes.open {
        layers.push(notes_menu(app, p));
    }
    layers.extend(sidebar::layers(app, p));
    if let Some(dialog) = when_done::layer(app, &crate::ui::Look::new(p)) {
        layers.push(dialog);
    }
    if let Some(dialog) = clip_dialog(app, p) {
        layers.push(dialog);
    }
    if let Some(dialog) = notes_clear_dialog(app, p) {
        layers.push(dialog);
    }
    if app.show_settings {
        layers.extend(settings::remote_dialog(app, p));
    }
    if let Some(dialog) = settings::highlight_dialog(app, p) {
        layers.push(dialog);
    }
    if let Some(picker) = settings::theme_picker(app, &crate::ui::Look::new(p)) {
        layers.push(picker);
    }
    if let Some((_, plan)) = app.settings_screen.typed.ask.as_ref() {
        layers.push(dialogs::recording_limit_dialog(plan, p));
    }
    if let Some(starter) = app.settings_screen.typed.guide {
        layers.push(start_guide::setup_guide(app, starter, p));
    }
    if let Some(dialog) = whats_new::dialog(app, p) {
        layers.push(dialog);
    }
    if let Some(dialog) = presets::dialog(app, p) {
        layers.push(dialog);
    }
    if let Some(dialog) = saved_prompts::dialog(app, p) {
        layers.push(dialog);
    }
    // A waiting question keeps the corner; the notice comes back once it is answered.
    match unseen_request(app, p) {
        Some(banner) => layers.push(banner),
        None => {
            if let Some(toast) = agent_control::opened_toast(app, p) {
                layers.extend(notice(app, toast));
            }
        }
    }
    if let Some(picture) = chat::lightbox(app, p) {
        layers.push(picture);
    }
    if let Some(toast) = status_toast(app, p) {
        layers.extend(notice(app, toast));
    }
    if let Some(toast) = limit_notice_toast(app, p) {
        layers.extend(notice(app, toast));
    }
    let now = crate::services_ui::now_millis();
    for layer in delivery::delivery_dialogs(&app.delivery, app.settings.full_access, now, p) {
        layers.push(layer);
    }
    for layer in scheduled_dialogs::layers(app, p) {
        layers.push(layer);
    }
    if app.layout == Layout::Delivery {
        if let Some(toast) = work::toast(app, p) {
            layers.extend(notice(app, toast));
        }
    }
    if let Some(merge) = pr_watch::merge_confirm(app, p) {
        layers.push(merge);
    }
    if let Some(tidy) = pr_watch::tidy_confirm(app, p) {
        layers.push(tidy);
    }
    if let Some(dialog) = pr_watch::command_dialog(app, p) {
        layers.push(dialog);
    }
    if let Some(picker) = branch_picker::branch_picker(app, p) {
        layers.push(picker);
    }
    if let Some(question) = missions::ask_layer(app, p) {
        layers.push(question);
    }
    if let Some(plan) = &app.agent_update.ask {
        let look = crate::ui::Look::new(p);
        let one = plan.names.len() == 1;
        layers.push(crate::ui::dialog_layer(
            &look,
            crate::ui::confirm(
                &look,
                if app.agent_update.installs {
                    crate::ui::Verb::Install
                } else {
                    crate::ui::Verb::Update
                },
                if one { "agent" } else { "pair" },
                &plan.named(),
                &format!(
                    "will be {} in a new shell tab. It runs: {}",
                    if app.agent_update.installs {
                        "installed"
                    } else {
                        "updated"
                    },
                    plan.commands()
                ),
                crate::app::Msg::AgentUpdate(crate::app::AgentUpdateMsg::Confirm),
                crate::app::Msg::AgentUpdate(crate::app::AgentUpdateMsg::Cancel),
            ),
        ));
    }
    if let Some(dialog) = layouts::dialog(app, p) {
        layers.push(dialog);
    }
    layers.extend(start_tour::layer(app, p));
    if let Some(name) = confirm_name(app) {
        let agents = app
            .confirm_close
            .and_then(|session| app.panes.iter().position(|p| p.snapshot.session == session))
            .map_or(1, |at| crate::app::agents_of(app, at));
        layers.push(confirm_dialog(name, agents, p));
    }
    layers.extend(dialogs::close_tabs_dialog(app, p));
    if let Some(action) = app.confirm_bridge {
        layers.push(bridge_dialog(action, app.bridge_previous.as_deref(), p));
    }
    if let Some(confirm) = &app.panel.accounts.confirm {
        layers.push(account_dialog(
            confirm,
            app.panel.accounts.tabs_choice.as_ref().map(Vec::len),
            p,
        ));
    }
    if app.panel.accounts.confirm_add {
        let replacing = app.panel.accounts.add_replace_id.as_ref().and_then(|id| {
            app.panel
                .accounts
                .view
                .as_ref()?
                .rows
                .iter()
                .find(|account| &account.id == id)
                .map(|account| account.name.clone())
        });
        layers.push(add_account_dialog(p, replacing));
    }
    if app.instructions.confirm_overwrite {
        if let Some(name) = app.instructions.editing {
            let look = crate::ui::Look::new(p);
            let question = crate::ui::confirm(
                &look,
                crate::ui::Verb::Overwrite,
                "file",
                name.as_str(),
                "will replace the version on disk with your edits.",
                Msg::ConfirmOverwriteInstruction,
                Msg::CancelOverwriteInstruction,
            );
            layers.push(crate::ui::dialog_layer(&look, question));
        }
    }
    if app.instructions.confirm_discard {
        if let Some(name) = app.instructions.editing {
            let look = crate::ui::Look::new(p);
            let question = crate::ui::confirm(
                &look,
                crate::ui::Verb::Discard,
                "draft",
                name.as_str(),
                "has unsaved changes. Leaving now discards them.",
                Msg::ConfirmDiscardInstruction,
                Msg::CancelDiscardInstruction,
            );
            layers.push(crate::ui::dialog_layer(&look, question));
        }
    }
    if app.layout == Layout::Files {
        if let Some(menu) = files_menus::view(app, p) {
            layers.push(menu);
        }
        if let Some(dialog) = files_scm::switch_dialog(&app.files.scm, &crate::ui::Look::new(p)) {
            layers.push(dialog);
        }
    }
    if let Some(dialog) = chat_head::dialogs(app, p) {
        layers.push(dialog);
    }
    if let Some(layer) = merge_back::layer(app, p) {
        layers.push(layer);
    }
    if let Some(layer) = compare::layer(app, p) {
        layers.push(layer);
    }
    for layer in rewind::layers(app, p) {
        layers.push(layer);
    }
    if let Some(toast) = nudge_toast(app, p) {
        layers.extend(notice(app, toast));
    }
    layers.extend(reopen_toast(app, p).and_then(|toast| notice(app, toast)));
    if app.restore.skipped {
        layers.push(restore::skipped_notice(p));
    }
    for layer in turn_dialogs::layers(app, &crate::ui::Look::new(p)) {
        layers.push(layer);
    }
    if let Some(dialog) = files_view::files_dialog(&app.files, p) {
        layers.push(dialog);
    }
    if let Some(dialog) = session_timeline::search_dialog(app, p) {
        layers.push(dialog);
    }
    if app.panel.skills.confirm_remove {
        layers.push(skills::remove_dialog(&app.panel.skills, p));
    }
    if let Some(dialog) = skills::replace_dialog(&app.panel.skills, p) {
        layers.push(dialog);
    }
    if let Some(form) = &app.panel.mcp.form {
        layers.push(mcp_form::form_dialog(form, p));
    }
    if let Some(dialog) = mcp::remove_dialog(&app.panel.mcp, p) {
        layers.push(dialog);
    }
    if let Some(delete) = &app.panel.recordings.confirm {
        layers.push(recording_dialog(delete, p));
    }
    if let Some(count) = app.panel.recordings.confirm_all_count {
        layers.push(recordings_all_dialog(count, p));
    }
    if let Some(version) = app.update.version.as_deref() {
        if app.update_confirm {
            let running = app.panes.iter().filter(|pane| !pane.ended()).count();
            layers.push(update_dialog(version, running, p));
        } else if app.update_offer_open {
            layers.push(dialogs_transfer::update_offer_dialog(
                version,
                &app.update.current_version,
                app.update_offer.as_ref(),
                app.update.mode == crate::updates::UpdateMode::Portable,
                p,
            ));
        }
    }
    if let Some(back) = app.update_back.as_ref().filter(|_| app.update_back_confirm) {
        layers.push(go_back_dialog(
            &app.update.current_version,
            &back.version,
            p,
        ));
    }
    if let Some(files) = app.confirm_quit.as_deref() {
        layers.push(dialogs::quit_dialog(
            files,
            app.db.unsaved_words(),
            &app.quit_stops,
            app.quit_only_files,
            p,
        ));
    }
    if let Some(preview) = &app.settings_import {
        layers.push(dialogs_transfer::settings_import_dialog(preview, p));
    }
    if let Some(dialog) = &app.data_import {
        layers.push(dialogs_import::data_import_dialog(
            dialog,
            app.old_app.is_some(),
            p,
        ));
    }
    if let Some(catch_up) = &app.catch_up {
        layers.push(dialogs::catch_up_dialog(catch_up, p));
    }
    if app.control.asking_on {
        layers.push(agent_control::turn_on_dialog(p));
    }
    for layer in [
        shortcut_settings::restore_layer(app, p),
        shortcut_sheet::sheet_layer(app, p),
        palette::palette_layer(app, p),
        files_finder::layer(app, p),
    ]
    .into_iter()
    .flatten()
    {
        layers.push(layer);
    }
    // Above everything, so a waiting request can always be answered.
    if let Some(prompt) = http_approval::layer(app, p) {
        layers.push(prompt);
    }
    layers
}

/// Whether the Files screen is in front with its Browser tab open and nothing drawn over it. The browser's native page
/// is above everything iced draws, so it shows only then. An overlay added here or in the Files screen counts.
pub(crate) fn browser_in_front(app: &App) -> bool {
    app.layout == Layout::Files
        && app.files.bottom_panel_open
        && app.files.bottom_panel == crate::files_ui::FilesBottomPanel::Browser
        && app.browser.menu.is_none()
        && !files_view::overlaid(app)
        && window_clear(app)
}

/// Whether nothing of the window itself is drawn over the page area.
fn window_clear(app: &App) -> bool {
    let p = crate::theme::palette_of(&app.settings);
    !app.show_settings
        && app.recording_replay.is_none()
        && !(app.show_settings && app.panel.accounts.account_menu.is_some())
        && covering(app, p).is_empty()
}

/// The part of a web page's room that leaves Pip's card in sight; the page is drawn over everything else.
pub(crate) fn beside_pip(app: &App, stage: iced::Rectangle) -> iced::Rectangle {
    if !pip_talks(app) {
        return stage;
    }
    [pip_over::intro_room(app), pip_note::room(app)]
        .into_iter()
        .flatten()
        .fold(stage, clear_of)
}

/// Cuts off the side of `stage` that `card` reaches into, whichever side costs the least.
fn clear_of(stage: iced::Rectangle, card: iced::Rectangle) -> iced::Rectangle {
    if stage.intersection(&card).is_none() {
        return stage;
    }
    let end = (stage.x + stage.width, stage.y + stage.height);
    let below = card.y + card.height;
    let narrower = iced::Rectangle {
        width: (card.x - stage.x).max(0.0),
        ..stage
    };
    let shorter = iced::Rectangle {
        height: (card.y - stage.y).max(0.0),
        ..stage
    };
    let lower = iced::Rectangle {
        y: below,
        height: (end.1 - below).max(0.0),
        ..stage
    };
    let after = card.x + card.width;
    let later = iced::Rectangle {
        x: after,
        width: (end.0 - after).max(0.0),
        ..stage
    };
    [narrower, shorter, lower, later]
        .into_iter()
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or(stage)
}

/// Whether nothing is drawn over the HTML preview's room.
pub(crate) fn preview_in_front(app: &App) -> bool {
    let screen_clear = match app.layout {
        Layout::Files => {
            let p = crate::theme::palette_of(&app.settings);
            !files_view::overlaid(app) && files_nav::overlay(&app.files, p).is_none()
        }
        Layout::Http => !http::covered(&app.http),
        Layout::Panel => true,
        _ => false,
    };
    screen_clear && window_clear(app)
}

fn main_view(app: &App) -> Element<'_, Msg> {
    let p = crate::theme::palette_of(&app.settings);
    let replaying = app.recording_replay.is_some();
    let mut body = if app.show_settings {
        row![sidebar(app, p), framed(app, p, settings_page(app, p))].height(Length::Fill)
    } else if replaying {
        row![sidebar(app, p), framed(app, p, replay::replay_page(app, p))].height(Length::Fill)
    } else if app.layout == Layout::Files && !app.settings.appearance.framed() {
        row![grid(app, p)].height(Length::Fill)
    } else {
        row![sidebar(app, p), framed(app, p, grid(app, p))].height(Length::Fill)
    };
    // The panes left their own chats selected; the panel reads the focused one.
    app.select_focused_chat();
    if app.drawer_shown() && !replaying && !app.show_settings {
        body = body.push(panel(app, p));
    }
    let content = if app.settings.appearance.framed() {
        column![]
    } else {
        column![top_bar(app, p)]
    };
    let page = crate::ui::region(p.bg, content.push(body))
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![page];
    // Pip floats over every page. Pushed first so menus and dialogs sit above it.
    // The connection form and a low chat's cards reach into Pip's corner.
    let in_the_way = app.db.connection_dialog_open || chat::hides_pip(app);
    let mut companion = Vec::new();
    if app.settings.companion && !replaying && !app.show_settings && !in_the_way {
        companion.push(crate::ui::seat_give_way(
            &app.pip_seated,
            companion_layer(app),
        ));
        if !app.pip_life.fx.particles.is_empty() {
            companion.push(crate::ui::seat_give_way(
                &app.pip_seated,
                companion_effects(app),
            ));
        }
    }
    layers = std::iter::once(one_layer(companion))
        .chain(overlays(app, p))
        .fold(layers, iced::widget::Stack::push);
    let dragging = app.panel.accounts.drag_source.is_some();
    crate::ui::on_release_anywhere(layers, dragging.then_some(Msg::AccountDragCancel))
}

fn limit_notice_toast(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let look = crate::ui::Look::new(p);
    if let Some(toast) = account_toast(app, &look) {
        return Some(toast);
    }
    if let Some(message) = &app.limit_warning {
        return Some(crate::ui::toast(
            &look,
            crate::ui::Severity::Warning,
            message.clone(),
            Vec::new(),
            Msg::DismissLimitWarning,
        ));
    }
    let suggestion = app.account_suggestion.as_ref()?;
    let name = app
        .panel
        .accounts
        .view
        .as_ref()
        .and_then(|view| view.rows.iter().find(|row| row.id == suggestion.to_id))
        .map(|row| row.name.clone())
        .unwrap_or_else(|| suggestion.to_id.clone());
    Some(crate::ui::toast(
        &look,
        crate::ui::Severity::Info,
        suggestion.message.clone(),
        vec![
            crate::ui::btn(&look, crate::ui::Kind::Default, format!("Switch to {name}"))
                .on_press(Msg::UseSuggestedAccount)
                .into(),
        ],
        Msg::AccountSuggestionDismissed,
    ))
}

/// A restart that failed, or what the last switch did.
fn account_toast(app: &App, look: &crate::ui::Look) -> Option<Element<'static, Msg>> {
    let accounts = &app.panel.accounts;
    if let Some(failed) = accounts.resume_failed.first() {
        return Some(crate::ui::toast(
            look,
            crate::ui::Severity::Error,
            format!(
                "Could not restart Claude Code in {}. {}",
                failed.cwd, failed.reason
            ),
            vec![crate::ui::btn(look, crate::ui::Kind::Default, "Try again")
                .on_press(Msg::RetryAccountResume)
                .into()],
            Msg::DismissAccountResume,
        ));
    }
    let notice = accounts.notice.as_ref()?;
    let undo = notice.undo.as_ref().map(|_| {
        crate::ui::btn(look, crate::ui::Kind::Default, "Undo")
            .on_press_maybe((!accounts.busy).then_some(Msg::UndoAccountSwitch))
            .into()
    });
    Some(crate::ui::toast(
        look,
        crate::ui::Severity::Info,
        notice.text.clone(),
        undo.into_iter().collect(),
        Msg::DismissAccountNotice,
    ))
}

fn project_settings_dialog(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let folder = app.home.project_settings.as_ref()?;
    let look = crate::ui::Look::new(p);
    let name = crate::recent::label(folder);
    let icon: Element<'static, Msg> =
        match app.home.icon_paths.get(folder).and_then(Option::as_deref) {
            Some(path) => crate::ui::project_icon(path, 96.0),
            None => crate::ui::icon_sized(crate::ui::icons::FOLDER, 96.0, look.p.text2),
        };
    let content = column![
        icon,
        crate::ui::t(&look, crate::ui::Role::Body, name),
        crate::ui::t(&look, crate::ui::Role::MonoSm, folder.clone()),
    ]
    .spacing(crate::ui::tokens::SP3);
    let dialog = crate::ui::dialog_frame(
        &look,
        "Project settings",
        content.into(),
        vec![
            crate::ui::btn(&look, crate::ui::Kind::Default, "Use detected icon")
                .on_press(Msg::UseDetectedProjectIcon(folder.clone()))
                .into(),
            crate::ui::btn(&look, crate::ui::Kind::Primary, "Choose image")
                .on_press(Msg::PickProjectIcon(folder.clone()))
                .into(),
            crate::ui::btn(&look, crate::ui::Kind::Ghost, "Done")
                .on_press(Msg::CloseProjectSettings)
                .into(),
        ],
    );
    Some(crate::ui::dialog_layer(&look, dialog))
}

/// A request whose pane is not on screen is still shown, in the bottom-right corner.
fn unseen_request(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let shown = matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel);
    let visible = app.visible();
    let banner = app.panes.iter().enumerate().find_map(|(i, pane)| {
        if shown && visible.iter().any(|(at, _)| *at == i) {
            return None;
        }
        agent_control::request_for(app, pane.snapshot.session, p)
    })?;
    Some(
        container(container(banner).max_width(420.0))
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .into(),
    )
}

/// Whether Pip walks to a waiting pane in this layout: only where the panes are.
pub fn pip_walks(layout: Layout) -> bool {
    matches!(layout, Layout::Grid | Layout::Focus)
}

/// The height Pip keeps clear while a pane on screen has a footer.
pub(crate) fn footer_room(app: &App) -> f32 {
    let mut room: f32 = 0.0;
    for (index, _) in app.visible() {
        let Some(pane) = app.panes.get(index) else {
            continue;
        };
        let session = pane.snapshot.session;
        let foot = if app.live.footers.contains(&session) {
            crate::theme::PANE_FOOT
        } else {
            0.0
        };
        // The row with Review and Commit under the terminal.
        room = room.max(foot + crate::app::quiet::chrome(app, session).reply);
    }
    room
}

/// Pip where it stands: its corner, where it was left, on a walk or in the hand. The focus countdown sits over it.
fn companion_layer(app: &App) -> Element<'_, Msg> {
    let now = std::time::Instant::now();
    let size = app.settings.pip.size.pixels();
    let (mut left, mut top) = crate::app::pip_place(app, now);
    let mut body = column![floating(app, now)].align_x(iced::Alignment::Center);
    let until = app.settings.pip.focus_until;
    if until > 0 {
        let look = crate::ui::Look::new(crate::theme::palette_of(&app.settings));
        let left_ms = (until - crate::services::now_millis()).max(0);
        let share = 1.0 - left_ms as f32 / crate::app::PIP_FOCUS_MS as f32;
        let chip = column![
            crate::ui::line(
                &look,
                crate::ui::Role::Caption,
                crate::ui::Ink::Text2,
                format!("Focus · {}", crate::focus_timer::clock(left_ms))
            ),
            crate::ui::bar(
                &look,
                Some(share.clamp(0.0, 1.0)),
                crate::ui::BarSize::Sm,
                crate::ui::Level::Normal,
                false
            ),
        ]
        .spacing(crate::ui::tokens::SP1)
        .padding([crate::ui::tokens::SP1, crate::ui::tokens::SP2]);
        let chip = iced::widget::container(crate::ui::float(&look, chip.into()))
            .width(FOCUS_CHIP.0)
            .height(FOCUS_CHIP.1);
        body = column![chip, body].align_x(iced::Alignment::Center);
        left = (left - (FOCUS_CHIP.0 - size).max(0.0) / 2.0)
            .min(app.window.width - FOCUS_CHIP.0 - 8.0)
            .max(0.0);
        top = (top - FOCUS_CHIP.1).max(0.0);
    }
    let placed = container(body)
        .padding(Padding {
            left,
            top,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill);
    pip_follow::follow(app, placed.into())
}

/// The focus countdown's width and the height it takes over Pip.
pub(crate) const FOCUS_CHIP: (f32, f32) = (124.0, 48.0);

/// What flies above Pip, from where Pip stands now.
fn companion_effects(app: &App) -> Element<'_, Msg> {
    let (x, y) = crate::app::pip_place(app, std::time::Instant::now());
    let effects = crate::ui::pip_fx::effects(
        app.pip_life.fx.particles.clone(),
        iced::Point::new(x, y),
        app.settings.pip.size.pixels(),
    );
    pip_follow::follow(app, effects)
}

fn grid(app: &App, p: Palette) -> Element<'_, Msg> {
    if let Some(page) = pages::page_view(app, p) {
        return page;
    }
    if app.layout == Layout::Tools {
        return tools::tools_view(app, p);
    }
    if app.layout == Layout::Http {
        return http::http_view(app, p);
    }
    if app.layout == Layout::Gallery {
        return gallery::gallery_view(p);
    }
    if app.layout == Layout::Files {
        return files_view::files_view(app, p);
    }
    if app.layout == Layout::Home {
        return home::home_view(app, p);
    }
    if app.layout == Layout::Missions {
        return missions::missions_view(app, p);
    }
    if matches!(app.layout, Layout::Services | Layout::Databases) {
        return services::services_view(app, p);
    }
    if app.layout == Layout::Delivery {
        if app.delivery.detail.is_none() && !app.delivery.pr_tool.open {
            return work::work_view(app, p);
        }
        let folder = app.settings.folder.as_deref().unwrap_or_default();
        let session = app
            .delivery
            .detail
            .as_ref()
            .is_some_and(|pane| app.pr_session(&pane.folder, pane.number).is_some());
        return delivery::delivery_view(&app.delivery, folder, p, session);
    }
    if app.layout == Layout::TeamBoard {
        return team_board::view(app, p);
    }
    if app.layout == Layout::Board {
        return sessions::board::board(app, p);
    }
    let mut layer = stack![].width(Length::Fill).height(Length::Fill);
    for (pair, area) in crate::app::compare::groups(app) {
        layer = layer.push(
            container(compare::group(app, pair, area, p)).padding(Padding {
                top: area.y,
                left: area.x,
                right: 0.0,
                bottom: 0.0,
            }),
        );
    }
    for (i, rect) in app.visible() {
        let Some(pane) = app.panes.get(i) else {
            continue;
        };
        let shown = pane_view(
            app,
            pane,
            i,
            iced::Rectangle::new(
                iced::Point::new(rect.x, rect.y),
                iced::Size::new(rect.w, rect.h),
            ),
            p,
        );
        let placed = container(landing_place(app, pane, p, shown)).padding(Padding {
            top: rect.y,
            left: rect.x,
            right: 0.0,
            bottom: 0.0,
        });
        layer = layer.push(placed);
    }
    if app.panes.is_empty() {
        layer = layer.push(container(empty_state(app, p)).width(app.grid_area().w.max(1.0)));
    } else if app.panes.iter().all(|pane| pane.mine.snooze.is_some()) {
        layer = layer.push(container(all_snoozed(app, p)).width(app.grid_area().w.max(1.0)));
    } else if crate::app::sessions::single(app.layout) {
        let room = app.grid_area().w;
        let held = if app.settings.appearance.framed() {
            top_bar::rings_room(app)
        } else {
            0.0
        };
        let tabs = sessions::strip::strip(app, p, (room - held).max(1.0));
        layer = layer.push(container(tabs).width((room - held).max(1.0)));
    }
    if app.layout == Layout::Panel {
        let area = app.grid_area();
        let beside = app.beside_width(app.sessions_room());
        let start = if app.side_shown(app.sessions_room()) {
            area.w
        } else {
            area.w + GAP
        };
        let side = sessions::panel::panel(app, p, beside - GAP);
        layer = layer.push(container(side).padding(Padding::ZERO.left(start)));
    }
    for strip in gutter_layers(app, p) {
        layer = layer.push(strip);
    }
    if let Some(menu) = pr_watch::menu(app, p) {
        layer = layer.push(menu);
    }
    let panes: Element<'_, Msg> = container(layer)
        .padding(GAP)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    match background::layer(app) {
        Some(picture) => stack![picture, panes]
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        None => panes,
    }
}

/// "Closed NAME" with a way back, for a few seconds after closing an agent session.
fn reopen_toast(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    use crate::app::tabs::TabsMsg;
    let offer = app.tabs.offer.as_ref()?;
    let look = crate::ui::Look::new(p);
    let reopen = crate::ui::btn(&look, crate::ui::Kind::Ghost, "Reopen")
        .size(crate::ui::Size::Sm)
        .on_press(Msg::Tabs(TabsMsg::Reopen));
    Some(crate::ui::toast(
        &look,
        crate::ui::Severity::Info,
        format!("Closed {}", crate::ui::fit_text(&offer.name, 40)),
        vec![reopen.into()],
        Msg::Tabs(TabsMsg::DismissOffer),
    ))
}

/// A grid pane as a place to drop a carried pane on, marked while the pointer holds one over it.
fn landing_place<'a>(
    app: &'a App,
    pane: &Pane,
    p: Palette,
    shown: Element<'a, Msg>,
) -> Element<'a, Msg> {
    use crate::app::carry::{CarryMsg, Thing};
    let look = crate::ui::Look::new(p);
    let thing = Thing::Pane(pane.snapshot.session.0);
    let landing = app.carry.landing() == Some(&thing);
    let held = app.carry.held.as_ref() == Some(&thing);
    crate::ui::drag::drag(shown)
        .target(move |over| Msg::Carry(CarryMsg::Over(thing.clone(), over)))
        .mark(landing.then_some((crate::ui::drag::Mark::Ring, look.p.accent)))
        .veil(held.then(|| crate::ui::look::alpha(look.p.well, 45.0)))
        .into()
}

fn gutter_layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    use crate::app::gutters::{gutters, GutterMsg};
    let look = crate::ui::Look::new(p);
    gutters(app)
        .into_iter()
        .map(|g| {
            let (axis, boundary) = (g.axis, g.boundary);
            let strip = crate::ui::gutter::gutter(
                &look,
                iced::Vector::new(g.area.w, g.area.h),
                axis == crate::splits::Axis::Cols,
                app.gutters.focused == Some((axis, boundary)),
                Msg::Gutter(GutterMsg::Start(axis, boundary)),
                |delta| Msg::Gutter(GutterMsg::Drag(delta)),
                Msg::Gutter(GutterMsg::End),
                Msg::Gutter(GutterMsg::Reset(axis, boundary)),
            );
            container(strip)
                .padding(Padding {
                    top: g.area.y,
                    left: g.area.x,
                    right: 0.0,
                    bottom: 0.0,
                })
                .into()
        })
        .collect()
}

/// The one notice about worktrees left from closed sessions.
fn nudge_toast(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    use crate::app::cleanup_nudge::NudgeMsg;
    let (_, name, count) = app.nudge.offer.as_ref()?;
    let look = crate::ui::Look::new(p);
    let clean = crate::ui::btn(&look, crate::ui::Kind::Ghost, "Clean up")
        .size(crate::ui::Size::Sm)
        .on_press(Msg::Nudge(NudgeMsg::CleanUp));
    Some(crate::ui::toast(
        &look,
        crate::ui::Severity::Info,
        dawsha_workspace::nudge_text(name, *count),
        vec![clean.into()],
        Msg::Nudge(NudgeMsg::Dismiss),
    ))
}

/// The widest the empty Sessions page's sentence gets.
const INVITATION: f32 = 320.0;

/// The Sessions page with nothing open: what to do first, and the button for it.
fn empty_state(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = crate::ui::Look::new(p);
    if app.link.is_none() {
        return center(crate::ui::t(
            &look,
            crate::ui::Role::Secondary,
            "Not connected to the session supervisor.",
        ))
        .into();
    }
    let (title, words, label, go) = if app.settings.folder.is_some()
        || !app.settings.sidebar.projects.is_empty()
    {
        (
            "No sessions yet",
            "Press Ctrl+N or pick a project in the sidebar. The agent starts in its folder right away.",
            "New session",
            Msg::ToggleNew,
        )
    } else {
        (
            "Add a project to get started",
            "A project is a name and a folder. Starting a session opens the agent in that folder.",
            "Add a project",
            Msg::PickFolder,
        )
    };
    invitation(&look, title, words, label, Some(go))
}

fn all_snoozed(app: &App, p: Palette) -> Element<'_, Msg> {
    invitation(
        &crate::ui::Look::new(p),
        "Every session is snoozed",
        "Wake one from Snoozed in the sidebar, or start a new session.",
        "New session",
        app.link.is_some().then_some(Msg::ToggleNew),
    )
}

/// A title, a line that wraps, and the one thing to do, in the middle of the room there is.
fn invitation<'a>(
    look: &crate::ui::Look,
    title: &'a str,
    words: &'a str,
    label: &'a str,
    go: Option<Msg>,
) -> Element<'a, Msg> {
    use crate::ui::{tokens::*, Kind, Role};
    let words =
        crate::ui::t(look, Role::Secondary, words).align_x(iced::alignment::Horizontal::Center);
    let button = crate::ui::btn(look, Kind::Primary, label).on_press_maybe(go);
    center(
        column![
            crate::ui::t(look, Role::CardTitle, title),
            container(words).max_width(INVITATION),
            button
        ]
        .spacing(SP3)
        .align_x(iced::Alignment::Center),
    )
    .padding(SP4)
    .into()
}

/// A pane's live terminal with its mouse input, used by the pane and by the board's peek.
fn pane_body<'a>(app: &'a App, pane: &'a Pane, i: usize, p: Palette) -> Element<'a, Msg> {
    if let Some(folder) = pane.missing.as_deref() {
        return restore::missing_folder(pane.snapshot.session, i, folder, p);
    }
    let session = pane.snapshot.session;
    app.chat.select(Some(session));
    if app.chat.shown {
        let shown = chat::pane_chat(app, p);
        return shown.map(move |message| Msg::FromPane(session, Box::new(message)));
    }
    let focused = i == app.focused;
    let mut terminal = mouse_area(terminal_text(app, pane, focused, i, p))
        .on_move(move |point| Msg::Hover(i, point))
        .on_press(Msg::Press(i))
        .on_release(Msg::Release)
        .on_double_click(Msg::DoubleClick(i))
        .on_right_press(Msg::Term(crate::app::term_tools::TermMsg::RightPress(i)))
        .on_exit(Msg::Sessions(crate::app::sessions::SessionsMsg::Unhover))
        .on_scroll(move |delta| Msg::Wheel(i, delta));
    if terminal::hovered_web(app, pane, i).is_some() {
        terminal = terminal.interaction(iced::mouse::Interaction::Pointer);
    }
    let terminal: Element<'a, Msg> = match app.terminal_caret(i) {
        Some(at) => crate::ui::ime::caret(terminal, at),
        None => terminal.into(),
    };
    let mut body: Element<'a, Msg> = container(terminal)
        .padding(PANE_PAD)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into();
    if let Some(banner) = agent_control::request_for(app, pane.snapshot.session, p) {
        let banner = container(banner)
            .padding(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Bottom);
        body = stack![body, banner].into();
    }
    let body = sessions::over_terminal(app, i, p, body);
    term_tools::over(app, pane, i, p, body)
}

fn pane_view<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    rect: iced::Rectangle,
    p: Palette,
) -> Element<'a, Msg> {
    let focused = i == app.focused;
    let header = pane_head::pane_header(app, pane, i, rect, p);
    let look = crate::ui::Look::new(p);
    let mut body = pane_body(app, pane, i, p);
    if let Some(bar) = pane_tabs::bar(app, i, rect, &look) {
        body = column![bar, body].into();
    }
    if let Some(drawer) = pane_drawer::view(app, pane, i, rect.height, &look, p) {
        body = column![body, drawer].into();
    }
    let frame = pane_quiet::frame(app, pane, i, focused, rect, &look, header, body);
    crate::ui::spotlight::mark("tour-pane", frame)
}

pub(crate) fn pane_menu_extras(app: &App, i: usize) -> Vec<(String, Option<Msg>)> {
    pane_head::menu_extras(app, i)
}
