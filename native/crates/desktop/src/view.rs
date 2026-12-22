//! Drawing: the top bar, the session list, the pane grid and the dialogs, in Quiet Slate.

use crate::app::{confirm_name, App, Layout, Msg};
use crate::pane::Pane;
use crate::theme::{palette, Palette, GAP, PANE_PAD};
use iced::widget::{center, column, container, mouse_area, row, stack, text};
use iced::{window, Element, Length, Padding};

mod account_card;
mod account_prefs;
mod accounts;
mod branch_picker;
mod chat;
mod clips;
mod companion;
mod db;
mod delivery;
mod dialogs;
mod files_debug;
mod files_explorer;
mod files_nav;
mod files_profiler;
mod files_profiler_chart;
mod files_scm;
mod files_testing;
mod files_view;
mod files_viewer;
mod gallery;
mod home;
mod home_board;
mod home_day;
mod home_limits;
mod home_marks;
mod home_needs;
mod home_ports;
mod home_pr;
mod home_upnext;
mod http;
#[cfg(test)]
mod layout_check;
mod mcp;
mod mcp_form;
mod menus;
pub mod mini;
mod missions;
mod missions_details;
mod missions_wizard;
mod notify_history;
mod panel;
mod pr_watch;
mod recordings;
mod services;
mod services_graph;
mod services_lists;
mod services_local;
mod services_pages;
mod session;
pub(crate) mod settings;
mod sidebar;
mod skills;
mod terminal;
mod tools;
mod top_bar;
mod usage;
mod worktrees;

use self::clips::{clip_dialog, clips_menu};
use self::companion::{pip, pip_for};
use self::dialogs::{
    account_dialog, add_account_dialog, bridge_dialog, confirm_dialog, recording_dialog,
    update_dialog,
};
use self::menus::{folder_menu, resume_menu};
use self::mini::mini_window;
use self::notify_history::{notes_clear_dialog, notes_menu};
use self::panel::panel;
use self::settings::settings_panel;
use self::sidebar::close_button;
use self::sidebar::sidebar;
use self::terminal::terminal_text;
use self::top_bar::{more_menu, new_session_menu, status_toast, top_bar};
use crate::theme::COMPANION_SIZE;

/// The window `window`: the Mini window's contents for the Mini window, otherwise the main window.
pub fn view(app: &App, window: window::Id) -> Element<'_, Msg> {
    if Some(window) == app.mini_window {
        return mini_window(app);
    }
    main_view(app)
}

fn main_view(app: &App) -> Element<'_, Msg> {
    let p = palette(app.settings.theme, app.settings.accent);
    let mut body = if matches!(app.layout, Layout::Files | Layout::Databases) {
        row![grid(app, p)].height(Length::Fill)
    } else {
        row![sidebar(app, p), grid(app, p)].height(Length::Fill)
    };
    if app.panel.open {
        body = body.push(panel(app, p));
    }
    let page = crate::ui::region(p.bg, column![top_bar(app, p), body])
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![page];
    // Pip floats over the terminals only: the other layouts have buttons in that corner (Home
    // shows Pip in its own card). Pushed first so menus and dialogs sit above it.
    if app.settings.companion && pip_floats(app.layout) {
        layers = layers.push(companion_layer(app));
    }
    if app.show_settings {
        layers = layers.push(settings_panel(app, p));
    }
    if app.show_view_menu {
        layers = layers.push(top_bar::view_menu(app, p));
    }
    if app.show_folders {
        layers = layers.push(folder_menu(app, p));
    }
    if app.show_resume {
        layers = layers.push(resume_menu(app, p));
    }
    if app.show_new {
        layers = layers.push(new_session_menu(app, p));
    }
    if app.show_more {
        layers = layers.push(more_menu(app, p));
    }
    if app.clips.open {
        layers = layers.push(clips_menu(app, p));
    }
    if app.notes.open {
        layers = layers.push(notes_menu(app, p));
    }
    if let Some(dialog) = clip_dialog(app, p) {
        layers = layers.push(dialog);
    }
    if let Some(dialog) = notes_clear_dialog(app, p) {
        layers = layers.push(dialog);
    }
    if let Some(toast) = status_toast(app, p) {
        layers = layers.push(toast);
    }
    if let Some(toast) = limit_notice_toast(app, p) {
        layers = layers.push(toast);
    }
    let now = crate::services_ui::now_millis();
    for layer in delivery::delivery_dialogs(&app.delivery, now, p) {
        layers = layers.push(layer);
    }
    if let Some(merge) = pr_watch::merge_confirm(app, p) {
        layers = layers.push(merge);
    }
    if let Some(picker) = branch_picker::branch_picker(app, p) {
        layers = layers.push(picker);
    }
    if let Some(name) = confirm_name(app) {
        layers = layers.push(confirm_dialog(name, p));
    }
    if let Some(action) = app.confirm_bridge {
        layers = layers.push(bridge_dialog(action, p));
    }
    if let Some(confirm) = &app.panel.accounts.confirm {
        layers = layers.push(account_dialog(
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
        layers = layers.push(add_account_dialog(p, replacing));
    }
    if app.instructions.confirm_overwrite {
        if let Some(name) = app.instructions.editing {
            let look = crate::ui::Look::new(p);
            layers = layers.push(crate::ui::confirm(
                &look,
                crate::ui::Verb::Overwrite,
                "file",
                name.as_str(),
                "will replace the version on disk with your edits.",
                Msg::ConfirmOverwriteInstruction,
                Msg::CancelOverwriteInstruction,
            ));
        }
    }
    if app.instructions.confirm_discard {
        if let Some(name) = app.instructions.editing {
            let look = crate::ui::Look::new(p);
            layers = layers.push(crate::ui::confirm(
                &look,
                crate::ui::Verb::Discard,
                "edits",
                name.as_str(),
                "will be lost.",
                Msg::ConfirmDiscardInstruction,
                Msg::CancelDiscardInstruction,
            ));
        }
    }
    if let Some(dialog) = files_view::files_dialog(&app.files, p) {
        layers = layers.push(dialog);
    }
    if app.panel.skills.confirm_remove {
        layers = layers.push(skills::remove_dialog(&app.panel.skills, p));
    }
    if let Some(form) = &app.panel.mcp.form {
        layers = layers.push(mcp_form::form_dialog(form, p));
    }
    if let Some(dialog) = mcp::remove_dialog(&app.panel.mcp, p) {
        layers = layers.push(dialog);
    }
    if let Some(delete) = &app.panel.recordings.confirm {
        layers = layers.push(recording_dialog(delete, p));
    }
    if let Some(version) = app.update.version.as_deref() {
        if app.update_confirm {
            layers = layers.push(update_dialog(version, p));
        } else if app.update_offer_open {
            layers = layers.push(dialogs::update_offer_dialog(version, p));
        }
    }
    if let Some(files) = app.confirm_quit.as_deref() {
        layers = layers.push(dialogs::quit_dialog(files, p));
    }
    if let Some(preview) = &app.settings_import {
        layers = layers.push(dialogs::settings_import_dialog(preview, p));
    }
    if let Some(catch_up) = &app.catch_up {
        layers = layers.push(dialogs::catch_up_dialog(catch_up, p));
    }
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

/// Whether Pip floats in the bottom-right corner for this layout.
pub fn pip_floats(layout: Layout) -> bool {
    matches!(layout, Layout::Grid | Layout::Focus)
}

/// Pip, in the bottom-right corner over the panes.
fn companion_layer(app: &App) -> Element<'_, Msg> {
    let picture = pip(pip_for(app, std::time::Instant::now()), COMPANION_SIZE);
    container(picture)
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom)
        .into()
}

fn grid(app: &App, p: Palette) -> Element<'_, Msg> {
    if app.layout == Layout::Databases {
        return db::databases_view(app, p);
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
    if app.layout == Layout::Chat {
        return chat::chat_view(app, p);
    }
    if app.layout == Layout::Home {
        return home::home_view(app, p);
    }
    if app.layout == Layout::Missions {
        return missions::missions_view(app, p);
    }
    if app.layout == Layout::Services {
        return services::services_view(&app.services, p);
    }
    if app.layout == Layout::Delivery {
        let project = app
            .settings
            .folder
            .as_deref()
            .map(crate::recent::label)
            .unwrap_or_default();
        return delivery::delivery_view(&app.delivery, project, p);
    }
    let mut layer = stack![].width(Length::Fill).height(Length::Fill);
    for (i, rect) in app.visible() {
        let Some(pane) = app.panes.get(i) else {
            continue;
        };
        let placed = container(pane_view(app, pane, i, rect.w, rect.h, p)).padding(Padding {
            top: rect.y,
            left: rect.x,
            right: 0.0,
            bottom: 0.0,
        });
        layer = layer.push(placed);
    }
    if app.panes.is_empty() {
        layer = layer.push(empty_state(app, p));
    }
    container(layer)
        .padding(GAP)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn empty_state(app: &App, p: Palette) -> Element<'_, Msg> {
    let message = if app.link.is_some() {
        "Start a shell or an agent from the bar above. Sessions keep running when this window closes."
    } else {
        "Not connected to the session supervisor."
    };
    center(text(message).size(14).color(p.text2)).into()
}

fn pane_view<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    w: f32,
    h: f32,
    p: Palette,
) -> Element<'a, Msg> {
    let focused = i == app.focused;
    let header = pane_header(app, pane, i, p);
    let body = mouse_area(terminal_text(app, pane, focused, p))
        .on_move(move |point| Msg::Hover(i, point))
        .on_press(Msg::Press(i))
        .on_release(Msg::Release)
        .on_double_click(Msg::DoubleClick(i))
        .on_scroll(move |delta| Msg::Wheel(i, delta));
    let look = crate::ui::Look::new(p);
    let body = container(body).padding(PANE_PAD).height(Length::Fill);
    crate::ui::pane_frame(&look, focused, pane.ended(), header, body.into(), w, h)
}

fn pane_header<'a>(app: &'a App, pane: &'a Pane, i: usize, p: Palette) -> Element<'a, Msg> {
    use crate::ui::{self, Ink, Role, Tone};
    let focused = i == app.focused;
    let base = ui::Look::new(p);
    let look = if focused { base.on_anchor() } else { base };
    let mut lead: Vec<Element<'a, Msg>> = vec![
        home_marks::agent_mark(&look, pane.kind, app.settings.theme),
        ui::pane_title(&look, focused, format!("{} · {}", i + 1, pane.name)).into(),
    ];
    if let Some(launch) = pane.launch.as_ref() {
        if let Some(status) = app
            .pane_git_roots
            .get(&launch.cwd)
            .and_then(|root| app.pane_git_status.get(root))
            .or_else(|| app.pane_git_status.get(&launch.cwd))
        {
            match status {
                crate::app::PaneGitStatus::Ready(status) => {
                    if let Some(branch) = status.info.branch.as_deref() {
                        lead.push(
                            ui::btn(&look, crate::ui::Kind::Ghost, branch.to_string())
                                .on_press(Msg::OpenPaneGit(i))
                                .into(),
                        );
                        lead.push(
                            ui::chip(
                                &look,
                                Tone::Muted,
                                format!(
                                    "{} changed · ↑{} ↓{}",
                                    status.info.files.len(),
                                    status.info.ahead,
                                    status.info.behind
                                ),
                            )
                            .into(),
                        );
                    }
                }
                crate::app::PaneGitStatus::Failed(error) => {
                    lead.push(ui::chip(&look, Tone::Needs, format!("Git: {error}")).into());
                }
                crate::app::PaneGitStatus::NotRepository => {}
            }
        }
    }
    lead.extend(pr_watch::header_items(app, pane, &look));
    let ink = if focused { Ink::Anchor } else { Ink::Needs };
    if let Some(code) = pane.exit {
        let note = match code {
            Some(c) => format!("Ended with code {c}. Press Enter to close."),
            None => "Ended. Press Enter to close.".to_string(),
        };
        let tone = if focused {
            Tone::NeedsOnDark
        } else {
            Tone::Needs
        };
        lead.push(ui::chip(&look, tone, note).into());
    } else if pane.offset > 0 {
        lead.push(
            ui::line(
                &look,
                Role::Secondary,
                ink,
                format!(
                    "{} lines back. Type or Shift+PageDown to return.",
                    pane.offset
                ),
            )
            .into(),
        );
    }
    ui::pane_header(
        &look,
        focused,
        lead,
        vec![close_button(i, look)],
        Msg::Focus(i),
    )
}
