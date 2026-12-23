//! Search, history, configuration, and workspace views in the Files explorer.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, SearchOption};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
#[path = "files_explorer_workspaces.rs"]
mod files_explorer_workspaces;
use iced::widget::{column, row};
use iced::Element;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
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
/// Draws the file search query and its options.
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
/// Draws grouped search results.
pub(super) fn search(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![
        search_box(state, p),
        replace_box(state, &look),
        search_summary(state, &look)
    ]
    .spacing(ui::tokens::SP3);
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

/// The replacement text, its preview and Replace all, under the search fields.
fn replace_box(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let mut body = column![row![
        ui::field(look, "Replace with", state.scm.replacement.clone())
            .on_input(|value| act(FilesMsg::ScmReplacement(value)))
            .on_submit(act(FilesMsg::ScmReplacePreview)),
        ui::btn(look, Kind::Default, "Preview").on_press_maybe(
            (!state.search.query.is_empty()).then(|| act(FilesMsg::ScmReplacePreview))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)]
    .spacing(ui::tokens::SP2);
    let Some(preview) = &state.scm.replace_preview else {
        return body.into();
    };
    body = body.push(ui::t(
        look,
        ui::Role::Secondary,
        format!(
            "{} file{} to change{}",
            preview.files.len(),
            if preview.files.len() == 1 { "" } else { "s" },
            if preview.truncated {
                " (preview limited)"
            } else {
                ""
            }
        ),
    ));
    for file in &preview.files {
        body = body.push(
            ui::list_row(look, file.path.clone())
                .light()
                .compact()
                .meta(format!("{} matches", file.matches)),
        );
    }
    if preview.truncated {
        body.push(ui::callout(
            look,
            ui::Severity::Warning,
            "Narrow the search before replacing all matching files.",
            None,
        ))
        .into()
    } else {
        body.push(
            ui::btn(look, Kind::Primary, "Replace all").on_press(act(FilesMsg::ScmReplaceAll)),
        )
        .into()
    }
}

/// The active file's saved versions, selected contents, diff, and confirmed restore action.
/// Draws the local history for the active project file.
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
        iced::widget::container(ui::t(&look, ui::Role::Secondary, path.to_string()))
            .padding([0.0, ui::tokens::SP3]),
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
    if let Some(error) = &state.history.commits_error {
        body = body.push(ui::error_block(
            &look,
            "Couldn't read the commits.",
            error.clone(),
            None,
            vec![ui::btn(&look, Kind::Default, "Retry")
                .on_press(act(FilesMsg::HistoryRefresh))
                .into()],
        ));
    }
    if state.history.list_request.is_some() {
        body = body.push(ui::loading(&look, "Reading file activity…"));
    } else if state.history.versions.is_empty() {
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
        let row = ui::list_row(&look, label)
            .selected(selected)
            .on_press(act(FilesMsg::HistorySelect(version.id.clone())));
        body = body.push(if version.source == dawsha_files::HistorySource::Git {
            row.secondary(version_meta(version))
        } else {
            row.meta(version_meta(version))
        });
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

/// What a version row says beside its name: who and when for a commit, the size for a saved copy.
fn version_meta(version: &dawsha_files::HistoryVersion) -> String {
    if version.source != dawsha_files::HistorySource::Git {
        return format!("{} bytes", version.size);
    }
    let date = i64::try_from(version.at)
        .ok()
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .map_or_else(
            || "Date unavailable".to_string(),
            |at| at.format("%b %e, %Y").to_string(),
        );
    format!("{} · {date}", version.by.as_deref().unwrap_or_default())
}

/// Lists project config values, opens their source lines, and reveals masked values on request.
/// Draws the project's configuration files.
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

/// Draws available checkouts from the workspace subview.
pub(super) fn workspaces(state: &FilesState, palette: Palette) -> Element<'_, Msg> {
    files_explorer_workspaces::view(state, palette)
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
