//! The Files screen: its activity rail, project explorer and open source files.

use super::{files_explorer, files_scm, files_viewer};
use crate::app::files::preview::{self, FileKind, PreviewMsg};
use crate::app::{App, Msg};
use crate::files_ui::{FilesMode, FilesMsg, FilesSplitter, FilesState};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

#[path = "files_encoding_menu.rs"]
mod files_encoding_menu;
#[path = "files_view_dialogs.rs"]
mod files_view_dialogs;
#[path = "files_view_helpers.rs"]
mod files_view_helpers;
#[path = "files_view_ide.rs"]
pub(super) mod files_view_ide;

use self::files_view_helpers::disk_notice;

const PATH_MENU_WIDTH: f32 = 200.0;

/// Draws the Files layout using the shared design system.
pub(super) fn files_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let explorer = match app.files.mode {
        FilesMode::Explorer | FilesMode::Debug => files_explorer::explorer(&app.files, p),
        FilesMode::Search => files_explorer::search(&app.files, p),
        FilesMode::Tests => super::files_testing::testing_view(
            &app.files.testing,
            app.settings.files_tests_rerun,
            p,
        ),
        FilesMode::Profiler => super::files_profiler::profiler_view(&app.files, p),
        FilesMode::SourceControl => files_scm::source_control(app, p),
        FilesMode::History => files_explorer::history(&app.files, p),
        FilesMode::Config => files_explorer::config(&app.files, p),
        FilesMode::Workspaces => files_explorer::workspaces(&app.files, p),
        FilesMode::Timelines => super::files_timeline::view(&app.files, p),
    };
    let rail = super::files_rail::view(app, p);
    let left = ui::region(p.chrome, explorer)
        .width(Length::Fixed(app.files.explorer_width.clamp(
            200.0,
            if app.window.width <= 1100.0 {
                226.0
            } else {
                560.0
            },
        )))
        .height(Length::Fill);
    let right_content: Element<'_, Msg> = if app.files.mode == FilesMode::Profiler
        && app.files.profiler.stage.is_some()
    {
        column![
            iced::widget::container(super::files_profiler_stage::view(app, p)).height(Length::Fill),
            super::files_bottom_panel::view(app, p),
            ui::seam(&look),
            super::files_status_bar::view(app, p),
        ]
        .into()
    } else {
        let mut editor = column![];
        if !app.files.tabs.is_empty() {
            editor = editor
                .push(files_viewer::tabs(&app.files, p))
                .push(ui::seam(&look))
                .push(files_path_bar(&app.files, &look))
                .push(ui::seam(&look));
        }
        if app
            .files
            .active_path()
            .and_then(|path| app.files.editors.get(path))
            .is_some_and(|document| document.truncated)
        {
            editor = editor.push(ui::callout(
                &look,
                ui::Severity::Info,
                "This file is larger than 5 MB. Only its first 2 MB are shown, and the file is read-only.",
                None,
            ));
        }
        // The explorer says it itself; anywhere else it is said over the file.
        let explorer_says = !app.files.shell.explorer_hidden
            && matches!(app.files.mode, FilesMode::Explorer | FilesMode::Debug);
        if let Some(said) = app.files.notice.clone().filter(|_| !explorer_says) {
            editor = editor.push(ui::callout(
                &look,
                ui::Severity::Info,
                said,
                Some(
                    ui::btn(&look, ui::Kind::Ghost, "Dismiss")
                        .on_press(Msg::Files(FilesMsg::DismissNotice))
                        .into(),
                ),
            ));
        }
        if let Some(notice) = disk_notice(&app.files, &look) {
            editor = editor.push(notice);
        }
        if let Some(notice) = files_view_ide::server_notice(&app.files, &look) {
            editor = editor.push(notice);
        }
        let diff = (app.files.mode == FilesMode::SourceControl)
            .then(|| files_scm::changes(app, p))
            .flatten();
        let options = super::files_editor::Options {
            dark: !app.settings.theme.is_light(),
            font_size: f32::from(app.settings.files_editor_font_size),
            wrap: app.settings.files_editor_wrap,
        };
        let viewer = diff.unwrap_or_else(|| {
            let main = files_viewer::viewer(&app.files, p, options);
            match &app.files.shell.split {
                Some(split) => super::files_shell::split(&app.files, split, main, p, options),
                None => main,
            }
        });
        let viewer = if let Some(overlay) = super::files_nav::overlay(&app.files, p) {
            iced::widget::stack![viewer, overlay].into()
        } else {
            viewer
        };
        // The page keeps its height while a file loads, so the panel under it never jumps.
        editor
            .push(iced::widget::container(viewer).height(Length::Fill))
            .push(super::files_bottom_panel::view(app, p))
            .push(ui::seam(&look))
            .push(super::files_status_bar::view(app, p))
            .into()
    };
    let inspector = super::files_side::view(app, p);
    let explorer_splitter = ui::splitter(
        &look,
        ui::SplitAxis::Vertical,
        ui::SeamEdge::End,
        "Resize explorer",
        Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Explorer)),
        Msg::Files(FilesMsg::ColumnResizeEnd),
    );
    let inspector_splitter: Option<Element<'_, Msg>> =
        (app.window.width >= 900.0 && !app.files.inspector_hidden).then(|| {
            ui::splitter(
                &look,
                ui::SplitAxis::Vertical,
                ui::SeamEdge::Start,
                "Resize inspector",
                Msg::Files(FilesMsg::ColumnResizeStart(FilesSplitter::Inspector)),
                Msg::Files(FilesMsg::ColumnResizeEnd),
            )
        });
    // Each drag strip takes the colour of the panel it resizes, so only its one pixel seam shows.
    let explorer_splitter = ui::region(p.chrome, explorer_splitter).height(Length::Fill);
    let mut horizontal = row![rail, ui::seam_v(&look)];
    if !app.files.shell.explorer_hidden {
        horizontal = horizontal.push(left).push(explorer_splitter);
    }
    let mut horizontal = horizontal.push(
        ui::region(p.surface, right_content)
            .width(Length::Fill)
            .height(Length::Fill),
    );
    if let Some(splitter) = inspector_splitter {
        horizontal = horizontal.push(ui::region(p.chrome, splitter).height(Length::Fill));
    }
    horizontal = horizontal.push(inspector);
    let screen: Element<'_, Msg> = column![
        super::files_run_bar::view(app, p),
        ui::seam(&look),
        horizontal
    ]
    .height(Length::Fill)
    .into();
    let mut screen = if app.files.debug.picker_open {
        iced::widget::stack![
            screen,
            ui::popup_layer(
                super::files_run_bar::picker(app, p),
                ui::Anchor::TopStart(12.0),
                Msg::Files(FilesMsg::DebugPickerToggle),
            )
        ]
        .into()
    } else {
        screen
    };
    screen = if app.files.encoding_menu_open {
        match files_encoding_menu::encoding_picker(&app.files, p) {
            Some(encoding) => iced::widget::stack![
                screen,
                ui::popup_layer(
                    encoding,
                    ui::Anchor::BottomEnd(220.0),
                    Msg::Files(FilesMsg::EncodingMenuToggle),
                )
            ]
            .into(),
            None => screen,
        }
    } else {
        screen
    };
    screen = files_view_ide::with_dialogs(&app.files, &look, screen);
    screen = super::files_side_tools::with_dialogs(app, &look, screen);
    screen = super::files_profiler_stage::with_confirm(&app.files.profiler, &look, screen);
    screen = super::files_preview::with_confirm(app, &look, screen);
    screen = super::files_breakpoints::with_dialogs(app, &look, screen);
    screen = super::files_shell::with_questions(&app.files, &look, screen);
    if let Some(id) = &app.files.history.confirm_restore {
        let label = app
            .files
            .history
            .versions
            .iter()
            .find(|version| &version.id == id)
            .and_then(|version| version.label.as_deref())
            .unwrap_or("saved version");
        let item = format!("{} ({label})", app.files.active_path().unwrap_or("file"));
        ui::modal(
            &look,
            screen,
            ui::confirm(
                &look,
                ui::Verb::Restore,
                "version",
                &item,
                "will replace the active file. Its current buffer stays in History.",
                Msg::Files(FilesMsg::HistoryConfirmRestore(true)),
                Msg::Files(FilesMsg::HistoryConfirmRestore(false)),
            ),
            Msg::Files(FilesMsg::HistoryConfirmRestore(false)),
        )
    } else {
        screen
    }
}

/// Whether the Files screen draws a picker, a menu or a dialog of its own over itself.
pub(super) fn overlaid(app: &App) -> bool {
    let files = &app.files;
    files.debug.picker_open
        || files.encoding_menu_open
        || (files.path_menu_open && files.active_path().is_some())
        || files_view_ide::has_dialog(files)
        || files.go_to_open
        || files.shell.replace.is_some()
        || files.shell.question.is_some()
        || files.shell.tab_menu.is_some()
        || files.shell.all_tabs
        || files.history.confirm_restore.is_some()
        || files.tabs_menu.is_some()
        || files.pr_send_menu.is_some()
        || files.pr.confirm_merge
        || files.deps.ask.is_some()
        || files.profiler.confirm.is_some()
        || files.previews.ask_download
        || files.debug.running_open
        || files.debug.line_menu.is_some()
        || files.debug.prompt.is_some()
        || files.debug.confirm_remove_all
        || files.debug.confirm_stop_all
}

fn files_path_bar<'a>(state: &FilesState, look: &Look) -> Element<'a, Msg> {
    let Some(path) = state.active_path() else {
        return Space::new().height(Length::Shrink).into();
    };
    let mut crumbs = row![]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    for (index, part) in path.split('/').enumerate() {
        if index > 0 {
            crumbs = crumbs.push(crumb_mark(look));
        }
        crumbs = crumbs.push(
            ui::t(look, Role::Secondary, part.to_string())
                .wrapping(iced::widget::text::Wrapping::None),
        );
    }
    if let Some(symbol) = active_symbol(state) {
        crumbs = crumbs
            .push(crumb_mark(look))
            .push(ui::t(look, Role::Label, symbol).wrapping(iced::widget::text::Wrapping::None));
    }
    let mode = ui::segmented(
        look,
        ui::SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "File",
                state.mode != FilesMode::SourceControl,
                Msg::Files(FilesMsg::SetMode(FilesMode::Explorer)),
            ),
            ui::segment(
                changes_label(state, path),
                state.mode == FilesMode::SourceControl,
                Msg::Files(FilesMsg::SetMode(FilesMode::SourceControl)),
            ),
        ],
    );
    let side_by_side: Element<'a, Msg> = if state.mode == FilesMode::SourceControl {
        ui::icon_btn(
            look,
            ui::icons::LAYOUT,
            "Side by side",
            IconSize::Sm,
            state.scm.side_by_side,
            Some(Msg::Files(FilesMsg::ScmLayout)),
        )
    } else {
        Space::new().into()
    };
    let bar = row![
        ui::icon_btn(
            look,
            ui::icons::CHEVRON_LEFT,
            "Back",
            IconSize::Sm,
            false,
            (state.nav_history.back_len() > 0).then_some(Msg::Files(FilesMsg::NavigationBack))
        ),
        ui::icon_btn(
            look,
            ui::icons::CHEVRON_RIGHT,
            "Forward",
            IconSize::Sm,
            false,
            (state.nav_history.forward_len() > 0)
                .then_some(Msg::Files(FilesMsg::NavigationForward))
        ),
        iced::widget::container(crumbs)
            .width(Length::Fill)
            .clip(true),
        preview_switch(state, path, look),
        mode,
        side_by_side,
        ui::anchored(
            ui::icon_btn(
                look,
                ui::icons::MORE,
                "More file actions",
                IconSize::Sm,
                state.path_menu_open,
                Some(Msg::Files(FilesMsg::PathMenuToggle))
            ),
            state.path_menu_open.then(|| path_menu(state, look)),
            Msg::Files(FilesMsg::PathMenuToggle),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center)
    .padding([0.0, ui::tokens::SP2]);
    let bar = ui::region(look.p.chrome, bar)
        .align_y(iced::Alignment::Center)
        .height(Length::Fixed(40.0))
        .width(Length::Fill);
    bar.into()
}

/// Preview | Source, for the files that have both.
fn preview_switch<'a>(state: &FilesState, path: &str, look: &Look) -> Element<'a, Msg> {
    let shown = match preview::file_kind(path) {
        Some(FileKind::Markdown | FileKind::Svg | FileKind::Html) => "Preview",
        Some(FileKind::PlantUml | FileKind::Mermaid) => "Diagram",
        Some(FileKind::Raster) | None => return Space::new().into(),
    };
    if state.mode == FilesMode::SourceControl {
        return Space::new().into();
    }
    let on = preview::previewing(state, path);
    let show = |value| Msg::Files(FilesMsg::Preview(PreviewMsg::Show(value)));
    ui::segmented(
        look,
        ui::SegStyle::Quiet,
        true,
        vec![
            ui::segment(shown, on, show(true)),
            ui::segment("Source", !on, show(false)),
        ],
    )
}

/// The path bar's "…" menu.
fn path_menu(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    ui::menu(
        look,
        PATH_MENU_WIDTH,
        vec![
            ui::menu_item(
                look,
                ui::Lead::None,
                "Follow the agent",
                None,
                state.shell.follow,
                Some(Msg::Files(FilesMsg::Shell(
                    crate::files_shell::ShellMsg::FollowToggle,
                ))),
            ),
            ui::menu_item(
                look,
                ui::Lead::None,
                "Ask an agent about this\u{2026}",
                None,
                false,
                state
                    .active_path()
                    .is_some_and(|path| state.editors.contains_key(path))
                    .then_some(Msg::Files(FilesMsg::AskAgent)),
            ),
            ui::menu_item(
                look,
                ui::Lead::None,
                "Open History",
                None,
                false,
                Some(Msg::Files(FilesMsg::SetMode(FilesMode::History))),
            ),
            ui::menu_item(
                look,
                ui::Lead::None,
                "Find stale callers",
                None,
                false,
                state
                    .stale_callers_request
                    .is_none()
                    .then_some(Msg::Files(FilesMsg::StaleCallersRun)),
            ),
            ui::menu_item(
                look,
                ui::Lead::None,
                "Open Changes",
                None,
                false,
                Some(Msg::Files(FilesMsg::SetMode(FilesMode::SourceControl))),
            ),
        ],
    )
}

/// "Changes", with the file's added and removed lines when git counted them.
fn changes_label(state: &FilesState, path: &str) -> String {
    let counted = state.scm.status.as_ref().and_then(|status| {
        status
            .info
            .files
            .iter()
            .find(|file| file.path == path)
            .filter(|file| file.added.is_some() || file.removed.is_some())
    });
    match counted {
        Some(file) => format!(
            "Changes +{} \u{2212}{}",
            file.added.unwrap_or(0),
            file.removed.unwrap_or(0)
        ),
        None => "Changes".to_string(),
    }
}

fn crumb_mark<'a>(look: &Look) -> Element<'a, Msg> {
    ui::icon_ink(look, ui::icons::CHEVRON_RIGHT, 12.0, ui::Ink::Text3)
}

fn active_symbol(state: &FilesState) -> Option<String> {
    let path = state.active_path()?;
    let document = state.editors.get(path)?;
    let line = document
        .editor
        .buffer()
        .position_of(document.editor.selections().primary().head)
        .line;
    state
        .outline_symbols
        .iter()
        .filter(|symbol| symbol.line <= line.saturating_add(1))
        .max_by_key(|symbol| symbol.line)
        .map(|symbol| symbol.name.clone())
}

pub(super) fn files_dialog(state: &FilesState, palette: Palette) -> Option<Element<'static, Msg>> {
    files_view_dialogs::files_dialog(state, palette)
}

/// Draws the diagnostics panel for sibling Files views.
pub(super) fn problems(
    state: &FilesState,
    look: &Look,
    counts: (usize, usize),
) -> Element<'static, Msg> {
    files_view_helpers::problems(state, look, counts)
}
