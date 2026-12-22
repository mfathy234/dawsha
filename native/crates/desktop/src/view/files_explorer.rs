//! The Files layout's explorer tree, its actions, and find-in-files results.

use crate::app::Msg;
use crate::files_tree::{is_folder, TreeRow};
use crate::files_ui::{FilesMsg, FilesState, SearchOption};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Lead, Look, Role, Tone};
use dawsha_files::EntryKind;
use iced::widget::{column, row};
use iced::{Element, Length};

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn actions(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let selected = state.selected.clone();
    let folder = selected.as_deref().is_some_and(|path| {
        state
            .listing
            .as_ref()
            .is_some_and(|listing| is_folder(&listing.files, &listing.ignored, path))
    });
    let icon = |icon, tip, on, message: Msg| {
        ui::icon_btn(look, icon, tip, ui::IconSize::Sm, on, Some(message))
    };
    let head = ui::group_header(
        look,
        "Explorer",
        vec![
            icon(
                ui::icons::PLUS,
                "New file",
                false,
                act(FilesMsg::AskNew(EntryKind::File)),
            ),
            icon(
                ui::icons::FOLDER,
                "New folder",
                false,
                act(FilesMsg::AskNew(EntryKind::Folder)),
            ),
            icon(
                ui::icons::DIM,
                "Show ignored",
                state.show_ignored,
                act(FilesMsg::ToggleIgnored),
            ),
            icon(ui::icons::REFRESH, "Refresh", false, act(FilesMsg::Refresh)),
            icon(
                ui::icons::FOLDER,
                "Open folder",
                false,
                act(FilesMsg::FileAction(
                    crate::file_actions::FileAction::QuickOpen,
                    None,
                )),
            ),
            icon(
                ui::icons::CODE,
                "Open folder in VS Code",
                false,
                act(FilesMsg::FileAction(
                    crate::file_actions::FileAction::QuickOpenVsCode,
                    None,
                )),
            ),
            icon(
                ui::icons::CODE,
                "Open solution in Visual Studio",
                false,
                act(FilesMsg::FileAction(
                    crate::file_actions::FileAction::QuickOpenVisualStudio,
                    None,
                )),
            ),
        ],
    );
    let Some(path) = selected else {
        return head;
    };
    let kind = if folder {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    let picked = row![
        ui::btn(look, Kind::Default, "Open").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenDefault,
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Open in VS Code").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenVsCode {
                line: None,
                column: None
            },
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Open in browser").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::OpenBrowser,
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Reveal").on_press(act(FilesMsg::FileAction(
            crate::file_actions::FileAction::Reveal,
            Some(path.clone())
        ))),
        ui::btn(look, Kind::Ghost, "Rename").on_press(act(FilesMsg::AskRename(path.clone()))),
        ui::btn(look, Kind::Ghost, "Move").on_press(act(FilesMsg::AskMove(path.clone()))),
        ui::btn(look, Kind::DangerQuiet, "Delete").on_press(act(FilesMsg::AskDelete(path, kind))),
    ]
    .spacing(ui::tokens::SP1)
    .wrap();
    column![head, picked].spacing(ui::tokens::SP1).into()
}

fn tree_row(row_data: &TreeRow, selected: bool, look: &Look) -> Element<'static, Msg> {
    let message = if row_data.folder {
        act(FilesMsg::ToggleFolder(row_data.path.clone()))
    } else {
        act(FilesMsg::Open(row_data.path.clone(), None))
    };
    let indent = "  ".repeat(row_data.depth);
    let lead = if row_data.folder {
        ui::icons::FOLDER
    } else {
        ui::icons::FILE
    };
    ui::list_row(look, format!("{indent}{}", row_data.name))
        .lead(Lead::Icon(lead))
        .light()
        .selected(selected)
        .on_press(message)
        .into()
}

fn tree(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    if state.folder.is_none() {
        return ui::empty_line(look, "Choose a folder first.");
    }
    if let Some(error) = &state.error {
        return ui::error_block(
            look,
            "Files could not be loaded",
            error.clone(),
            None,
            Vec::new(),
        );
    }
    let Some(listing) = &state.listing else {
        return ui::loading(look, "Loading files…");
    };
    let rows = state.tree_rows();
    if rows.is_empty() {
        return ui::empty_line(
            look,
            if listing.files.is_empty() {
                "This project has no files."
            } else {
                "No files match."
            },
        );
    }
    let selected = state.selected.as_deref();
    let items = rows
        .iter()
        .map(|row_data| tree_row(row_data, selected == Some(row_data.path.as_str()), look));
    ui::scroll(
        look,
        column(items).spacing(ui::tokens::SP1).width(Length::Fill),
    )
}

/// The explorer: actions for the selected entry above the project tree.
pub(super) fn explorer(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut content = column![actions(state, &look)]
        .spacing(ui::tokens::SP3)
        .height(Length::Fill);
    if let Some(notice) = &state.notice {
        let severity = if notice.starts_with("Could not") || notice.starts_with("Choose") {
            ui::Severity::Error
        } else {
            ui::Severity::Info
        };
        content = content.push(ui::callout(
            &look,
            severity,
            notice.clone(),
            Some(
                ui::btn(&look, Kind::Ghost, "Dismiss")
                    .on_press(act(FilesMsg::DismissNotice))
                    .into(),
            ),
        ));
    }
    content.push(tree(state, &look)).into()
}

fn search_toggle(
    label: &'static str,
    on: bool,
    option: SearchOption,
    look: &Look,
) -> Element<'static, Msg> {
    ui::chip(look, if on { Tone::Accent } else { Tone::Muted }, label)
        .on_press(act(FilesMsg::SearchToggle(option)))
        .into()
}

/// The Files search form.
pub(super) fn search_box(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let form = &state.search;
    column![
        ui::field(&look, "Search in files", &form.query)
            .search()
            .on_input(|value| act(FilesMsg::SearchText(value)))
            .on_submit(act(FilesMsg::SearchSubmit)),
        row![
            search_toggle("Aa", form.match_case, SearchOption::MatchCase, &look),
            search_toggle("ab", form.whole_word, SearchOption::WholeWord, &look),
            search_toggle(".*", form.regex, SearchOption::Regex, &look),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::field(&look, "Files to include, e.g. *.ts, src/**", &form.include)
            .on_input(|value| act(FilesMsg::SearchIncludeText(value)))
            .on_submit(act(FilesMsg::SearchSubmit)),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn search_summary(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    if state.searching {
        return ui::loading(look, "Searching…");
    }
    if let Some(error) = &state.search_error {
        return ui::tc(look, ui::Role::Secondary, ui::Ink::Danger, error.clone()).into();
    }
    match &state.results {
        Some(found) => ui::t(
            look,
            ui::Role::Secondary,
            crate::files_ui::search_summary(found),
        )
        .into(),
        None => ui::t(
            look,
            ui::Role::Secondary,
            "Search the files of this project. Ignored files are skipped.",
        )
        .into(),
    }
}

/// The search pane with grouped file results and line previews.
pub(super) fn search(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body =
        column![search_box(state, p), search_summary(state, &look)].spacing(ui::tokens::SP3);
    if let Some(found) = &state.results {
        for file in &found.files {
            body = body.push(ui::group_header(&look, file.path.clone(), Vec::new()));
            for item in &file.matches {
                body = body.push(
                    ui::list_row(&look, item.text.clone())
                        .light()
                        .meta(item.line.to_string())
                        .on_press(act(FilesMsg::Open(file.path.clone(), Some(item.line)))),
                );
            }
        }
    }
    ui::scroll(&look, body)
}

/// The active file's saved versions, selected contents, diff, and confirmed restore action.
pub(super) fn history(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let Some(path) = state.active_path() else {
        return ui::empty(
            &look,
            "No file selected",
            "Open a file to view its history.",
            Vec::new(),
        );
    };
    let mut body = column![
        ui::group_header(
            &look,
            "History",
            vec![ui::icon_btn(
                &look,
                ui::icons::REFRESH,
                "Refresh",
                ui::IconSize::Sm,
                false,
                Some(act(FilesMsg::HistoryRefresh))
            ),]
        ),
        ui::t(&look, ui::Role::Secondary, path.to_string()),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(error) = &state.history.error {
        body = body.push(ui::error_block(
            &look,
            "History could not be loaded",
            error.clone(),
            None,
            Vec::new(),
        ));
    }
    if state.history.versions.is_empty() {
        body = body.push(ui::empty_line(&look, "No saved versions yet."));
    }
    let current_selected = state.history.selected.as_deref() == Some("now");
    body = body.push(
        ui::list_row(&look, "Now")
            .selected(current_selected)
            .meta("Unsaved buffer")
            .on_press(act(FilesMsg::HistorySelect("now".to_string()))),
    );
    for version in &state.history.versions {
        let label = version
            .label
            .clone()
            .unwrap_or_else(|| match version.source {
                dawsha_files::HistorySource::You => "Saved".to_string(),
                dawsha_files::HistorySource::Agent => "Agent edit".to_string(),
                dawsha_files::HistorySource::Git => "Commit".to_string(),
                dawsha_files::HistorySource::Buffer => "Unsaved buffer kept".to_string(),
                dawsha_files::HistorySource::Disk => "Disk version kept".to_string(),
            });
        let selected = state.history.selected.as_deref() == Some(version.id.as_str());
        body = body.push(
            ui::list_row(&look, label)
                .selected(selected)
                .meta(format!("{} bytes", version.size))
                .on_press(act(FilesMsg::HistorySelect(version.id.clone()))),
        );
    }
    if let Some(selected) = state.history.selected.as_deref() {
        let mut compare = row![ui::btn(&look, Kind::Default, "Compare with current")
            .on_press(act(FilesMsg::HistoryCompareWith("now".to_string())))];
        for version in &state.history.versions {
            if version.id == selected {
                continue;
            }
            let label = version
                .label
                .clone()
                .unwrap_or_else(|| "Saved version".to_string());
            compare = compare.push(
                ui::btn(&look, Kind::Ghost, format!("Compare with {label}"))
                    .on_press(act(FilesMsg::HistoryCompareWith(version.id.clone()))),
            );
        }
        if selected != "now" {
            compare = compare.push(
                ui::btn(&look, Kind::Primary, "Restore")
                    .on_press(act(FilesMsg::HistoryAskRestore(selected.to_string()))),
            );
        }
        body = body.push(compare.spacing(ui::tokens::SP1).wrap());
    }
    if let Some(text) = &state.history.text {
        body = body.push(ui::card(
            &look,
            ui::tc(&look, Role::Mono, Ink::Text, text.clone()),
        ));
    }
    for (added, text) in &state.history.comparison {
        let tone = if *added { Ink::Done } else { Ink::Danger };
        body = body.push(ui::tc(
            &look,
            Role::Secondary,
            tone,
            format!("{} {}", if *added { "+" } else { "−" }, text),
        ));
    }
    ui::scroll(&look, body)
}

/// Lists project config values, opens their source lines, and reveals masked values on request.
pub(super) fn config(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![ui::group_header(
        &look,
        "Config",
        vec![ui::icon_btn(
            &look,
            ui::icons::REFRESH,
            "Refresh config",
            ui::IconSize::Sm,
            false,
            Some(act(FilesMsg::ConfigRefresh)),
        )]
    )]
    .spacing(ui::tokens::SP2);
    body = body.push(
        ui::field(&look, "Filter keys", state.config.filter.clone())
            .on_input(|filter| Msg::Files(FilesMsg::ConfigFilter(filter))),
    );
    if let Some(error) = &state.config.error {
        body = body.push(ui::error_block(
            &look,
            "Config could not be loaded",
            error.clone(),
            None,
            Vec::new(),
        ));
    } else if state.config.files.is_empty() {
        body = body.push(ui::empty_line(
            &look,
            "No appsettings, launchSettings, or .env files in this project.",
        ));
    }
    let environments = config_environments(&state.config.files);
    if !environments.is_empty() {
        let mut choices = row![ui::chip(
            &look,
            if state.config.environment.is_empty() {
                ui::Tone::Accent
            } else {
                ui::Tone::Muted
            },
            "Base files only",
        )
        .on_press(Msg::Files(FilesMsg::ConfigEnvironment(String::new())))];
        for environment in environments {
            choices = choices.push(
                ui::chip(
                    &look,
                    if state.config.environment.eq_ignore_ascii_case(&environment) {
                        ui::Tone::Accent
                    } else {
                        ui::Tone::Muted
                    },
                    environment.clone(),
                )
                .on_press(Msg::Files(FilesMsg::ConfigEnvironment(environment))),
            );
        }
        body = body.push(choices.spacing(ui::tokens::SP1).wrap());
    }
    for file in &state.config.files {
        if let Some(error) = &file.error {
            body = body.push(ui::group_header(&look, file.path.clone(), Vec::new()));
            body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
        }
    }
    let rows = crate::file_config::config_rows(&state.config.files, &state.config.environment);
    let mut current_scope: Option<String> = None;
    let filter = state.config.filter.trim().to_ascii_lowercase();
    for row in rows
        .into_iter()
        .filter(|row| filter.is_empty() || row.key.to_ascii_lowercase().contains(&filter))
    {
        if current_scope.as_deref() != Some(row.scope.as_str()) {
            if !row.scope.is_empty() {
                body = body.push(ui::group_header(&look, row.scope.clone(), Vec::new()));
            }
            current_scope = Some(row.scope.clone());
        }
        let Some(winner) = row.sources.last() else {
            continue;
        };
        let file = state
            .config
            .files
            .iter()
            .find(|file| file.path == winner.path);
        let entry = file.and_then(|file| {
            file.entries
                .iter()
                .find(|entry| entry.line == winner.line && entry.key == row.key)
        });
        let revealed = state
            .config
            .revealed
            .get(&(winner.path.clone(), winner.line));
        let shown = revealed
            .or(winner.value.as_ref())
            .cloned()
            .unwrap_or_else(|| "Hidden".to_string());
        let overridden = row
            .sources
            .get(..row.sources.len().saturating_sub(1))
            .unwrap_or_default();
        let overridden_text = if overridden.is_empty() {
            String::new()
        } else {
            format!(
                "Overrides {}",
                overridden
                    .iter()
                    .map(|source| source.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let source = format!(
            "{}{}:{}",
            winner.path,
            winner
                .profile
                .as_ref()
                .map(|profile| format!(" ({profile})"))
                .unwrap_or_default(),
            winner.line
        );
        let mut row_view = ui::list_row(&look, format!("{}  {shown}", row.key))
            .light()
            .meta(if overridden_text.is_empty() {
                source.clone()
            } else {
                format!("{source} · {overridden_text}")
            })
            .on_press(act(FilesMsg::Open(winner.path.clone(), Some(winner.line))));
        if let Some(entry) = entry {
            if entry.masked && revealed.is_none() {
                row_view = row_view.trailing(
                    ui::btn(&look, Kind::Ghost, format!("Reveal {}", row.key)).on_press(act(
                        FilesMsg::ConfigReveal(winner.path.clone(), entry.key.clone(), winner.line),
                    )),
                );
            }
        }
        body = body.push(row_view);
    }
    ui::scroll(&look, body)
}

/// Lists Git checkouts for the current project and switches Files to a revalidated selection.
pub(super) fn workspaces(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![ui::group_header(
        &look,
        "Checkouts",
        vec![ui::icon_btn(
            &look,
            ui::icons::REFRESH,
            "Refresh checkouts",
            ui::IconSize::Sm,
            false,
            Some(act(FilesMsg::WorkspacesRefresh)),
        )]
    )]
    .spacing(ui::tokens::SP2);
    if let Some(error) = &state.workspaces.error {
        body = body.push(ui::error_block(
            &look,
            "Checkouts could not be loaded",
            error.clone(),
            None,
            Vec::new(),
        ));
    }
    if !state.workspaces.git && state.workspaces.error.is_none() {
        body = body.push(ui::empty_line(&look, "This folder is not a Git checkout."));
    }
    for entry in &state.workspaces.entries {
        let label = if entry.detached {
            format!(
                "Detached · {}",
                entry.head.chars().take(8).collect::<String>()
            )
        } else if entry.branch.is_empty() {
            "Folder · No Git branch".to_string()
        } else {
            entry.branch.clone()
        };
        let status = [
            entry.main.then_some("main checkout"),
            entry.unavailable.then_some("unavailable"),
            entry.locked.then_some("locked"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let meta = if status.is_empty() {
            label
        } else {
            format!("{label} · {status}")
        };
        let item = ui::list_row(&look, entry.folder.clone())
            .selected(state.folder.as_deref() == Some(entry.folder.as_str()))
            .meta(meta);
        body = body.push(if entry.unavailable {
            item
        } else {
            item.on_press(act(FilesMsg::WorkspaceSelect(entry.folder.clone())))
        });
    }
    ui::scroll(&look, body)
}

fn config_environments(files: &[crate::file_config::ConfigFile]) -> Vec<String> {
    let mut names: Vec<String> = files
        .iter()
        .filter_map(|file| file.environment.clone())
        .collect();
    for file in files {
        for entry in &file.entries {
            if let Some(profile) = entry.profile.as_deref() {
                let is_environment = entry.key.eq_ignore_ascii_case("ASPNETCORE_ENVIRONMENT")
                    || entry.key.eq_ignore_ascii_case("DOTNET_ENVIRONMENT");
                if is_environment {
                    if let Some(value) = entry.value.as_deref() {
                        let _ = profile;
                        names.push(value.to_string());
                    }
                }
            }
        }
    }
    names.sort_by_key(|name| name.to_ascii_lowercase());
    names.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    names
}
