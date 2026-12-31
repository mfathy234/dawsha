//! Drawing: the top bar, the session list, the pane grid and the dialogs, in Quiet Slate.

use crate::app::{confirm_name, App, Layout, Msg};
use crate::pane::Pane;
use crate::theme::{Palette, GAP, PANE_PAD};
use iced::widget::{center, column, container, mouse_area, row, stack};
use iced::{window, Element, Length, Padding};

pub(crate) use crate::ui::chat_rows::column_width as chat_column;
pub(crate) use chat::under_corner as chat_under_corner;

/// The height of a compared pair's header and footer, as Dawsha 1's.
pub(crate) const COMPARE_HEAD: f32 = 40.0;

pub(crate) use settings::{scroll_id as settings_scroll_id, PAGES_CARD};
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
mod clash;
mod clips;
pub(crate) mod companion;
mod compare;
pub mod connected_accounts;
mod day;
mod db;
mod db_beside;
pub mod delivery;
mod delivery_pr_tool;
mod delivery_review;
mod delivery_review_body;
mod delivery_review_diff;
mod dialogs;
mod dialogs_import;
mod dialogs_transfer;
mod drawer_commands;
mod drawing;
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
mod limit_switch;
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
mod news;
mod notebook;
mod notify_history;
mod orch;
pub(crate) mod own_account;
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
mod plan_dialog;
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
mod session_timeline;
mod sessions;
mod side_chat;
mod slow;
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
mod lantern_offer;
pub(crate) mod settings;
mod shortcut_settings;
pub mod shortcut_sheet;
mod sidebar;
pub(crate) use sidebar::face_of;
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
mod work_releases;
mod work_releases_cards;
mod workshop;
mod workshop_flat;
mod workshop_peek;
mod workshop_plan;
pub(crate) mod workshop_review;

mod work_rows;
mod work_sessions;
mod work_tickets;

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
use crate::app::title_bar::TitleMsg;

/// The limit numbers of the top bar, to tell when they changed.
pub(crate) fn limit_numbers(app: &App) -> Vec<(crate::pane::Kind, String, u8)> {
    top_bar::limits::usage(app)
        .into_iter()
        .flat_map(|usage| {
            let agent = usage.agent;
            usage
                .windows
                .into_iter()
                .map(move |window| (agent, window.name, window.percent))
        })
        .collect()
}

/// The end of a terminal as Mini's detail reads it, to tell when that window has something new to show.
pub(crate) fn mini_screen(pane: &Pane) -> String {
    mini_detail::screen_tail(pane, crate::pane::STATUS_TAIL_ROWS)
}

/// The window `window`: the Mini window's contents for the Mini window, otherwise the main window.
pub fn view(app: &App, window: window::Id) -> Element<'_, Msg> {
    crate::ui::paper::lay(&app.settings);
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

/// The page, with the Sidebar frame's slim row over it or over its tab row. The same two layers whatever the frame and
/// the row's height, so that a page keeps its place (how far it is scrolled, what is being typed) when they change.
fn framed<'a>(app: &'a App, p: Palette, page: Element<'a, Msg>) -> Element<'a, Msg> {
    let framed = app.settings.appearance.framed();
    let (bar, under) = if framed {
        (top_bar::frame_bar(app, p), app.top_height())
    } else {
        (iced::widget::Space::new().into(), 0.0)
    };
    let page = container(page).padding(Padding::ZERO.top(under));
    stack![page, bar].width(Length::Fill).into()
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
    let empty = || iced::widget::Space::new().into();
    layers.extend(
        covering(app, p)
            .into_iter()
            .map(|slot| slot.unwrap_or_else(empty)),
    );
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
    let menu = menu || app.pages_bar.menu.is_some();
    // An error stays until it is closed, so it must not stand on the page's own buttons.
    let raised =
        container(toast).padding(iced::Padding::ZERO.bottom(crate::app::pip_life::foot_room(app)));
    // The notice keeps to the terminals' corner while the database pane stands at the window's right.
    let beside = iced::Padding::ZERO.right(app.db_pane_right());
    (!menu).then(|| {
        container(crate::ui::notice_mark(&app.notice_reach, raised))
            .padding(beside)
            .into()
    })
}

/// Whether Pip may put a card over the page.
fn pip_talks(app: &App) -> bool {
    app.settings.companion && app.recording_replay.is_none() && !app.show_settings
}

/// Every overlay a web page has to hide for. Pip's own cards are not here: a page only makes room for those.
/// Each has a place of its own, filled or not, so opening one never restarts or takes over another's animation or
/// typed text.
fn covering(app: &App, p: Palette) -> Vec<Option<Element<'_, Msg>>> {
    // The chat's own dialogs belong to the focused pane.
    app.select_focused_chat();
    let mut slots: Vec<Option<Element<'_, Msg>>> = Vec::new();
    slots.push(
        pip_talks(app)
            .then(|| group(pip_over::layers(app, p)))
            .flatten(),
    );
    let undo = (app.layout == Layout::Home && !app.show_settings)
        .then(|| home::undo_toast(app, p))
        .flatten();
    slots.push(undo.and_then(|toast| notice(app, toast)));
    slots.push(project_settings_dialog(app, p));
    slots.push(pip_dialog::home_dialog(app, p));
    slots.push(app.show_view_menu.then(|| top_bar::view_menu(app, p)));
    slots.push(group(pages::dialogs(app, p)));
    slots.push(notebook::dialog(app, p));
    slots.push(group(notebook::diagram_layers(app, p)));
    slots.push(notebook::fact_dialog(app, p));
    slots.push(drawing::dialog(app, p));
    slots.push(group(chat_thread::overlays(app, p)));
    slots.push(group(sessions::overlays(app, p)));
    slots.push(db::beside::dialog(app, p));
    slots.push(app.show_folders.then(|| folder_menu(app, p)));
    slots.push(app.show_resume.then(|| resume::picker(app, p)));
    slots.push(app.shell_history.open.then(|| shell_history_menu(app, p)));
    slots.push(app.show_new.then(|| new_session_menu(app, p)));
    slots.push(group(start_new::layer(app, p)));
    slots.push(group(start_chat::layer(app, p)));
    slots.push(app.ask.picking().map(|ask| ask_menu::ask_menu(app, ask, p)));
    slots.push(app.show_more.then(|| more_menu(app, p)));
    slots.push(app.show_limits.then(|| limits_menu::limits_menu(app, p)));
    slots.push(app.clips.open.then(|| clips_menu(app, p)));
    slots.push(app.notes.open.then(|| notes_menu(app, p)));
    slots.push(group(sidebar::layers(app, p)));
    slots.push(when_done::layer(app, &crate::ui::Look::new(p)));
    slots.push(clip_dialog(app, p));
    slots.push(notes_clear_dialog(app, p));
    slots.push(
        app.show_settings
            .then(|| group(settings::remote_dialog(app, p)))
            .flatten(),
    );
    slots.push(settings::highlight_dialog(app, p));
    let limits = app.settings_screen.typed.ask.as_ref();
    slots.push(limits.map(|(_, plan)| dialogs::recording_limit_dialog(plan, p)));
    let guide = app.settings_screen.typed.guide;
    slots.push(guide.map(|starter| start_guide::setup_guide(app, starter, p)));
    slots.push(day::layer(app, p));
    slots.push(day::delete_dialog(app, p));
    slots.push(whats_new::dialog(app, p));
    slots.push(lantern_offer::dialog(app, p));
    slots.push(lantern_offer::bar(app, p));
    slots.push(presets::dialog(app, p));
    slots.push(saved_prompts::dialog(app, p));
    // A waiting question keeps the corner; the notice comes back once it is answered.
    let banner = unseen_request(app, p);
    let opened = banner
        .is_none()
        .then(|| agent_control::opened_toast(app, p))
        .flatten();
    slots.push(banner);
    slots.push(opened.and_then(|toast| notice(app, toast)));
    slots.push(chat::lightbox(app, p));
    slots.push(status_toast(app, p).and_then(|toast| notice(app, toast)));
    slots.push(leaving_status(app, p).and_then(|toast| notice(app, toast)));
    slots.push(limit_notice_toast(app, p).and_then(|toast| notice(app, toast)));
    slots.push(leaving_limit(app, p).and_then(|toast| notice(app, toast)));
    slots.push(group(delivery::delivery_dialogs(
        &app.delivery,
        app.settings.full_access,
        p,
    )));
    slots.push(group(scheduled_dialogs::layers(app, p)));
    let work = (app.layout == Layout::Delivery)
        .then(|| work::toast(app, p))
        .flatten();
    slots.push(work.and_then(|toast| notice(app, toast)));
    slots.push(work_releases_cards::dialog(app, p));
    slots.push(pr_watch::merge_confirm(app, p));
    slots.push(pr_watch::tidy_confirm(app, p));
    slots.push(pr_watch::command_dialog(app, p));
    slots.push(branch_picker::branch_picker(app, p));
    slots.push(group(orch::layers(app, p)));
    slots.push(group(limit_switch::layers(app, p)));
    slots.push(missions::ask_layer(app, p));
    slots.push(app.agent_update.ask.as_ref().map(|plan| {
        let look = crate::ui::Look::new(p);
        let one = plan.names.len() == 1;
        crate::ui::dialog_layer(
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
        )
    }));
    slots.push(layouts::dialog(app, p));
    slots.push(group(start_tour::layer(app, p)));
    slots.push(confirm_name(app).map(|name| {
        let agents = app
            .confirm_close
            .and_then(|session| app.panes.iter().position(|p| p.snapshot.session == session))
            .map_or(1, |at| crate::app::agents_of(app, at));
        confirm_dialog(name, agents, p)
    }));
    slots.push(group(dialogs::close_tabs_dialog(app, p)));
    slots.push(
        app.confirm_bridge
            .map(|action| bridge_dialog(action, app.bridge_previous.as_deref(), p)),
    );
    slots.push(app.panel.accounts.confirm.as_ref().map(|confirm| {
        account_dialog(
            confirm,
            app.panel.accounts.tabs_choice.as_ref().map(Vec::len),
            p,
        )
    }));
    slots.push(own_account::move_dialog(app, p));
    slots.push(app.panel.accounts.confirm_add.then(|| {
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
        add_account_dialog(p, replacing)
    }));
    let overwrite = app
        .instructions
        .editing
        .filter(|_| app.instructions.confirm_overwrite);
    slots.push(overwrite.map(|name| {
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
        crate::ui::dialog_layer(&look, question)
    }));
    let discard = app
        .instructions
        .editing
        .filter(|_| app.instructions.confirm_discard);
    slots.push(discard.map(|name| {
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
        crate::ui::dialog_layer(&look, question)
    }));
    let files = app.layout == Layout::Files;
    slots.push(files.then(|| files_menus::view(app, p)).flatten());
    slots.push(
        files
            .then(|| files_scm::switch_dialog(&app.files.scm, &crate::ui::Look::new(p)))
            .flatten(),
    );
    slots.push(chat_head::dialogs(app, p));
    slots.push(merge_back::layer(app, p));
    slots.push(compare::layer(app, p));
    slots.push(clash::layer(app, p));
    slots.push(chat_box::parked_dialog(app, &crate::ui::Look::new(p)));
    slots.push(group(rewind::layers(app, p)));
    slots.push(nudge_toast(app, p).and_then(|toast| notice(app, toast)));
    slots.push(reopen_toast(app, p).and_then(|toast| notice(app, toast)));
    slots.push(app.restore.skipped.then(|| restore::skipped_notice(p)));
    slots.push(group(turn_dialogs::layers(app, &crate::ui::Look::new(p))));
    slots.push(files_view::files_dialog(&app.files, p));
    slots.push(session_timeline::search_dialog(app, p));
    slots.push(
        app.panel
            .skills
            .confirm_remove
            .then(|| skills::remove_dialog(&app.panel.skills, p)),
    );
    slots.push(skills::replace_dialog(&app.panel.skills, p));
    slots.push(
        app.panel
            .mcp
            .form
            .as_ref()
            .map(|form| mcp_form::form_dialog(form, p)),
    );
    slots.push(mcp::remove_dialog(&app.panel.mcp, p));
    let recordings = &app.panel.recordings;
    slots.push(
        recordings
            .confirm
            .as_ref()
            .map(|delete| recording_dialog(delete, p)),
    );
    slots.push(
        recordings
            .confirm_all_count
            .map(|count| recordings_all_dialog(count, p)),
    );
    slots.push(app.update.version.as_deref().and_then(|version| {
        if app.update_confirm {
            let running = app.panes.iter().filter(|pane| !pane.ended()).count();
            Some(update_dialog(version, running, p))
        } else {
            app.update_offer_open.then(|| {
                dialogs_transfer::update_offer_dialog(
                    version,
                    &app.update.current_version,
                    app.update_offer.as_ref(),
                    app.update.mode == crate::updates::UpdateMode::Portable,
                    p,
                )
            })
        }
    }));
    let back = app.update_back.as_ref().filter(|_| app.update_back_confirm);
    slots.push(back.map(|back| go_back_dialog(&app.update.current_version, &back.version, p)));
    slots.push(app.confirm_quit.as_deref().map(|files| {
        dialogs::quit_dialog(
            files,
            app.db.unsaved_words(),
            &app.quit_stops,
            app.quit_only_files,
            p,
        )
    }));
    slots.push(
        app.settings_import
            .as_ref()
            .map(|preview| dialogs_transfer::settings_import_dialog(preview, p)),
    );
    slots.push(
        app.data_import
            .as_ref()
            .map(|dialog| dialogs_import::data_import_dialog(dialog, app.old_app.is_some(), p)),
    );
    slots.push(
        app.control
            .asking_on
            .then(|| agent_control::turn_on_dialog(p)),
    );
    slots.push(shortcut_settings::restore_layer(app, p));
    slots.push(settings::reset_layer(app, p));
    slots.push(shortcut_sheet::sheet_layer(app, p));
    slots.push(palette::palette_layer(app, p));
    slots.push(files_finder::layer(app, p));
    // Above everything, so a waiting request can always be answered. One question at a time.
    let request = http_approval::layer(app, p);
    slots.push(
        request
            .is_none()
            .then(|| db::agent_strip::layer(app, p))
            .flatten(),
    );
    slots.push(request);
    slots
}

/// Layers that share one place among the overlays.
fn group<'a>(layers: impl IntoIterator<Item = Element<'a, Msg>>) -> Option<Element<'a, Msg>> {
    let layers: Vec<_> = layers.into_iter().collect();
    (!layers.is_empty()).then(|| one_layer(layers))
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
        && app.pages_bar.menu.is_none()
        && app.recording_replay.is_none()
        && !(app.show_settings && app.panel.accounts.account_menu.is_some())
        && covering(app, p).iter().all(Option::is_none)
}

/// The part of a web page's room that leaves Pip's card in sight; the page is drawn over everything else.
pub(crate) fn beside_pip(app: &App, stage: iced::Rectangle) -> iced::Rectangle {
    if !pip_talks(app) {
        return stage;
    }
    // The cards are placed on the page, the native page in the window.
    let beside = |mut card: iced::Rectangle| {
        card.x += crate::ui::paper::insets().left;
        card.y += crate::ui::paper::insets().top;
        card
    };
    [pip_over::intro_room(app), pip_note::room(app)]
        .into_iter()
        .flatten()
        .map(beside)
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

/// Under everything at the window's top: what no control there takes moves the window, as a title bar does. The layer
/// is there without one too, so the page over it keeps its place and what it remembers.
fn free_places(app: &App) -> Element<'_, Msg> {
    let height = crate::app::title_bar::height(app.settings.appearance.framed());
    let strip = iced::widget::Space::new()
        .width(Length::Fill)
        .height(height);
    let mut place = iced::widget::mouse_area(strip);
    if app.title_bar.merged {
        place = place
            .on_press(Msg::Title(TitleMsg::Press))
            .on_right_press(Msg::Title(TitleMsg::Menu));
    }
    container(place)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The window's own buttons, over everything: a window can be closed whatever is open in it.
fn window_buttons(app: &App, p: Palette) -> Element<'_, Msg> {
    if !app.title_bar.merged {
        return iced::widget::Space::new().into();
    }
    let height = crate::app::title_bar::height(app.settings.appearance.framed());
    let shown = crate::ui::caption::Caption {
        size: (crate::app::title_bar::BUTTON, height),
        active: app.window_is_focused,
        maximized: app.title_bar.maximized,
    };
    let sends = [TitleMsg::Minimize, TitleMsg::Maximize, TitleMsg::Close].map(Msg::Title);
    let buttons = crate::ui::caption::caption(&crate::ui::Look::new(p), shown, sends);
    container(buttons)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .into()
}

/// The docked panel. In the Sidebar frame it reaches the window's top, where the window's own buttons stand.
fn docked_panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let under = if app.settings.appearance.framed() && app.title_bar.merged {
        crate::theme::FRAME_BAR
    } else {
        0.0
    };
    container(panel(app, p))
        .padding(Padding::ZERO.top(under))
        .into()
}

fn main_view(app: &App) -> Element<'_, Msg> {
    let p = crate::theme::palette_of(&app.settings);
    let replaying = app.recording_replay.is_some();
    let mut body = if app.show_settings {
        // Settings has the window to itself. The projects list stays in the row, without width, to keep its place.
        let list = container(sidebar(app, p)).width(0).clip(true);
        row![list, framed(app, p, settings_page(app, p))].height(Length::Fill)
    } else if replaying {
        row![sidebar(app, p), framed(app, p, replay::replay_page(app, p))].height(Length::Fill)
    } else if app.layout == Layout::Files && !app.settings.appearance.framed() {
        row![grid(app, p)].height(Length::Fill)
    } else {
        row![sidebar(app, p), framed(app, p, grid(app, p))].height(Length::Fill)
    };
    // The panes left their own chats selected; the panel reads the focused one.
    app.select_focused_chat();
    let paged = replaying || app.show_settings;
    // A press on the panel moves it; anything else that brings it or takes it away does not.
    let moved = app
        .moves
        .panel
        .filter(|(since, _)| !paged && crate::ui::motion::moving(*since, crate::ui::motion::PANEL));
    let way = crate::ui::shift::Way::Right(0.0);
    let mut going: Element<'_, Msg> = iced::widget::Space::new().into();
    if app.drawer_shown() && !paged {
        let side = docked_panel(app, p);
        body = body.push(match moved {
            Some((since, true)) => {
                crate::ui::shift::arrive(side, since, crate::ui::motion::PANEL, way)
            }
            _ => side,
        });
    } else if let Some((since, false)) = moved {
        let side =
            crate::ui::shift::leave(docked_panel(app, p), since, crate::ui::motion::PANEL, way);
        let under = if app.settings.appearance.framed() {
            0.0
        } else {
            app.top_height()
        };
        going = container(side)
            .padding(Padding::ZERO.top(under))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .into();
    }
    // An empty place where the top bar is not, so the page under it is the same one in both frames.
    let content = if app.settings.appearance.framed() {
        column![iced::widget::Space::new()]
    } else {
        column![top_bar(app, p)]
    };
    let scene = background::scene(app);
    let look = crate::ui::Look::new(p);
    let sheet = sidebar::ruled(app);
    // A page that scrolls ends with its sheet, not on the cork under it.
    let body = body.padding(Padding::ZERO.bottom(crate::ui::paper::under(&look, sheet)));
    let page = crate::ui::ambient::ground(&look, scene, sheet, content.push(body));
    let pins = board_pins(app, &look, sheet);
    let mut layers = stack![free_places(app), page, pins, going];
    // Pip floats over every page. Pushed first so menus and dialogs sit above it.
    // The connection form and a low chat's cards reach into Pip's corner, and so does what the hand holds in the walk.
    let walks = app.layout == Layout::Workshop && app.workshop.walking;
    let in_the_way = app.db.connection_dialog_open || chat::hides_pip(app) || walks;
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
    let pet = !companion.is_empty();
    layers = std::iter::once(one_layer(companion))
        .chain(std::iter::once(news::layer(app, p, pet)))
        .chain(overlays(app, p))
        .chain(std::iter::once(window_buttons(app, p)))
        .fold(layers, iced::widget::Stack::push);
    let dragging = app.panel.accounts.drag_source.is_some();
    let page = crate::ui::on_release_anywhere(layers, dragging.then_some(Msg::AccountDragCancel));
    let page = row![crate::ui::paper::coil(&look, sheet), page];
    crate::ui::paper::mount(&look, title_grip(app), page)
}

/// The top of a board's frame: a place to move the window by.
fn title_grip(app: &App) -> Element<'_, Msg> {
    let place = iced::widget::mouse_area(
        iced::widget::Space::new()
            .width(Length::Fill)
            .height(Length::Fill),
    );
    if !app.title_bar.merged {
        return place.into();
    }
    place
        .on_press(Msg::Title(TitleMsg::Press))
        .on_right_press(Msg::Title(TitleMsg::Menu))
        .into()
}

/// How far over a pane's edge its pin is, clear of the marks in its header.
const PIN_UP: f32 = 3.0;

/// Cork board's pins over the open terminals, the projects and the docked panel. The red string runs from the session
/// the person works in to the panel that shows it.
fn board_pins<'a>(
    app: &App,
    look: &crate::ui::Look,
    sheet: crate::ui::paper::Page,
) -> Element<'a, Msg> {
    use crate::ui::paper::Pin;
    if look.stuff != Some(crate::ui::paper::Stuff::Cork) {
        return iced::widget::Space::new().into();
    }
    let single = sheet.tabs > 0.0;
    let origin = (sheet.side + GAP, app.top_height() + GAP);
    let spots: Vec<(usize, iced::Point)> = if sheet.sheet {
        Vec::new()
    } else {
        app.visible()
            .into_iter()
            .map(|(i, rect)| {
                // Over a row of tabs it stands at the far end, where it covers no name.
                let (x, y) = if single {
                    (rect.w - 24.0, 0.0)
                } else {
                    (rect.w / 2.0, rect.y)
                };
                (
                    i,
                    iced::Point::new(origin.0 + rect.x + x, origin.1 + y - PIN_UP),
                )
            })
            .collect()
    };
    let edge = app.window.width - sheet.panel;
    let panel =
        (sheet.panel > 0.0).then(|| iced::Point::new(edge + sheet.panel / 2.0, origin.1 - PIN_UP));
    // It runs level in the gap over the pane to the panel's side, and not at all where another pane is in its way.
    let string = app
        .visible()
        .into_iter()
        .find(|(i, _)| *i == app.focused)
        .zip(spots.iter().find(|(i, _)| *i == app.focused))
        .filter(|_| sheet.panel > 0.0)
        .filter(|((_, own), _)| {
            single
                || !app.visible().iter().any(|(_, other)| {
                    other.x > own.x && other.y < own.y && other.y + other.h > own.y
                })
        })
        .map(|(_, (_, at))| (*at, iced::Point::new(edge + 2.0, at.y)));
    // On the folded projects it would stand on the button that unfolds them.
    let list = (sheet.side > 0.0 && !app.sidebar_folded()).then(|| Pin {
        at: iced::Point::new(sheet.side / 2.0, sheet.top + 7.0),
        blue: true,
    });
    let red = |at| Pin { at, blue: false };
    let pins = spots
        .iter()
        .map(|(_, at)| red(*at))
        .chain(panel.filter(|_| string.is_none()).map(red))
        .chain(string.map(|(_, end)| red(end)))
        .chain(list)
        .collect();
    crate::ui::paper::pins(pins, string)
}

/// The status notice on its way out.
fn leaving_status(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let (since, words) = app.moves.status.as_ref()?;
    let leaving =
        app.status.is_empty() && crate::ui::motion::moving(*since, crate::ui::motion::LEAVE);
    leaving.then(|| {
        crate::ui::leaving_toast(
            &crate::ui::Look::new(p),
            top_bar::tone(words),
            words.clone(),
            Msg::DismissStatus,
            *since,
        )
    })
}

/// The usage limit warning on its way out.
fn leaving_limit(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let (since, words) = app.moves.limit.as_ref()?;
    let leaving =
        app.limit_warning.is_none() && crate::ui::motion::moving(*since, crate::ui::motion::LEAVE);
    leaving.then(|| {
        crate::ui::leaving_toast(
            &crate::ui::Look::new(p),
            crate::ui::Severity::Warning,
            words.clone(),
            Msg::DismissLimitWarning,
            *since,
        )
    })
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
    let face = sidebar::folder_face(app, folder);
    let icon: Element<'static, Msg> = crate::ui::project_face(&look, &face, 96.0, 1.0);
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
    let size = crate::app::pip_seat::size(app);
    let (mut left, mut top) = crate::app::pip_place(app, now);
    let wide = companion::wide(app, size);
    left -= wide - size;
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
        left = (left - (FOCUS_CHIP.0 - wide).max(0.0) / 2.0)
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
        crate::app::pip_seat::size(app),
    );
    pip_follow::follow(app, effects)
}

fn grid(app: &App, p: Palette) -> Element<'_, Msg> {
    if let Some(page) = orch::page(app, p) {
        return page;
    }
    if let Some(page) = pages::page_view(app, p) {
        return page;
    }
    if app.layout == Layout::Workshop {
        return workshop::page(app, p);
    }
    if app.layout == Layout::Slow {
        return slow::page(app, p);
    }
    if app.layout == Layout::Orchestrator {
        return orch::factory_page(app, p);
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
    // Left of the terminals the database pane moves everything here to its right.
    let shift = Padding::ZERO.left(app.grid_area().x);
    if app.db_pane_fills() {
        // The database pane has the terminals' room.
    } else if app.panes.is_empty() {
        let empty = container(empty_state(app, p)).width(app.grid_area().w.max(1.0));
        layer = layer.push(container(empty).padding(shift));
    } else if app.panes.iter().all(|pane| pane.mine.snooze.is_some()) {
        let snoozed = container(all_snoozed(app, p)).width(app.grid_area().w.max(1.0));
        layer = layer.push(container(snoozed).padding(shift));
    } else if crate::app::sessions::single(app.layout) {
        let room = app.grid_area().w;
        let room = sessions::strip::room(app, room);
        let tabs = sessions::strip::strip(app, p, room);
        layer = layer.push(container(container(tabs).width(room)).padding(shift));
        let line = sessions::strip::open(app, &crate::ui::Look::new(p), room);
        layer = layer.push(container(line).padding(shift));
    }
    for part in db_beside::layers(app, p) {
        layer = layer.push(part);
    }
    let columns = app.columns();
    let behind = columns.side && columns.shared && columns.db_front;
    if app.layout == Layout::Panel && !behind {
        let area = app.grid_area();
        let beside = app.beside_width(app.sessions_room());
        let pane = if app.db_pane_left() {
            0.0
        } else {
            app.db_pane_span()
        };
        let start = pane
            + area.x
            + if app.side_shown(app.sessions_room()) {
                area.w
            } else {
                area.w + GAP
            };
        let side = sessions::panel::panel(app, p, beside - GAP);
        // In a column shared with the database pane the switch stands above the panel.
        let top = if columns.side && columns.shared {
            crate::app::db::SWITCH
        } else {
            0.0
        };
        layer = layer.push(container(side).padding(Padding {
            top,
            left: start,
            ..Padding::ZERO
        }));
        if top > 0.0 {
            let switch = db::beside::switch(app, p, beside - GAP);
            layer = layer.push(container(switch).padding(Padding::ZERO.left(start + GAP)));
        }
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
    if let Some(page) = orch::session_page(app, session.0) {
        return page;
    }
    app.chat.select(Some(session));
    if app.chat.shown {
        let shown = chat::pane_chat(app, p);
        return shown.map(move |message| Msg::FromPane(session, Box::new(message)));
    }
    pane_terminal(app, pane, i, p)
}

/// The terminal itself, whatever else the pane shows in its place.
fn pane_terminal<'a>(app: &'a App, pane: &'a Pane, i: usize, p: Palette) -> Element<'a, Msg> {
    let focused = i == app.focused
        && !crate::app::db::beside::has_keys(app)
        && !crate::app::workshop::has_keys(app);
    let mut terminal = mouse_area(terminal_text(app, pane, focused, i, p))
        .on_press(Msg::Press(i))
        .on_release(Msg::Release)
        .on_double_click(Msg::DoubleClick(i))
        .on_right_press(Msg::Term(crate::app::term_tools::TermMsg::RightPress(i)))
        .on_exit(Msg::Sessions(crate::app::sessions::SessionsMsg::Unhover))
        .on_scroll(move |delta| Msg::Wheel(i, delta));
    if terminal::hovered_web(app, pane, i).is_some() {
        terminal = terminal.interaction(iced::mouse::Interaction::Pointer);
    }
    let terminal = crate::ui::on_moves(terminal, move |point| app.pointer_over(i, point));
    let terminal: Element<'a, Msg> = match app.terminal_caret(i) {
        Some(at) => crate::ui::ime::caret(terminal, at),
        None => terminal,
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
    let focused = i == app.focused && !crate::app::db::beside::has_keys(app);
    let header = pane_head::pane_header(app, pane, i, rect, p);
    let look = crate::ui::Look::new(p);
    let mut body = pane_body(app, pane, i, p);
    if let Some(panel) = side_chat::panel(app, pane.snapshot.session, &look) {
        body = if rect.width < 760.0 {
            panel
        } else {
            row![body, panel].spacing(crate::ui::tokens::SP1).into()
        };
    }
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
