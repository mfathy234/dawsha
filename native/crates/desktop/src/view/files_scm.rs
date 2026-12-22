//! The Files source control panel and its file diffs.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ScmAction, ScmDiff, ScmQuickAction, ScmState, SearchOption};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Tone};
use chrono::{DateTime, Local, Utc};
use iced::widget::{column, row};
use iced::Element;

fn format_size(bytes: u64) -> String {
    let (unit, divisor) = if bytes >= 1024 * 1024 {
        ("MB", 1024_u64 * 1024)
    } else {
        ("KB", 1024_u64)
    };
    let whole = bytes / divisor;
    let fraction = bytes % divisor * 10 / divisor;
    format!("{whole}.{fraction} {unit}")
}

fn commit_date(timestamp: u64) -> String {
    i64::try_from(timestamp)
        .ok()
        .and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0))
        .map(|date| date.with_timezone(&Local).format("%x %H:%M").to_string())
        .unwrap_or_else(|| "Unknown date".to_string())
}

/// Draws the Files source control panel.
pub(super) fn source_control(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.files.scm;
    let head = ui::page_header(
        &look,
        "Source control",
        None,
        vec![ui::btn(&look, Kind::Default, "Refresh")
            .on_press(Msg::Files(FilesMsg::ScmRefresh))
            .into()],
    );
    let mut body = column![head].spacing(ui::tokens::SP4);
    if let Some(notice) = &state.notice {
        body = body.push(ui::callout(&look, ui::Severity::Info, notice.clone(), None));
    }
    let Some(status) = &state.status else {
        let message = if state.busy {
            "Loading changes…"
        } else {
            "No repository status loaded."
        };
        return ui::page(&look, column![body, ui::empty_line(&look, message)]);
    };
    body = body.push(ui::chip(
        &look,
        Tone::Muted,
        format!(
            "Branch: {}",
            status.info.branch.as_deref().unwrap_or("detached")
        ),
    ));
    body = body.push(ui::chip(
        &look,
        Tone::Muted,
        format!(
            "{} changed · {} ahead · {} behind",
            status.info.files.len(),
            status.info.ahead,
            status.info.behind
        ),
    ));
    let mut staged = column![].spacing(ui::tokens::SP1);
    let mut changes = column![].spacing(ui::tokens::SP1);
    let mut has_staged = false;
    let mut has_changes = false;
    for file in &status.info.files {
        let selected = state.selected.as_deref() == Some(file.path.as_str());
        let is_staged = file.index != '.';
        let is_changed = file.worktree != '.' || file.untracked;
        let status_name = if file.conflicted {
            "Conflict"
        } else if file.untracked {
            "New"
        } else {
            "Changed"
        };
        let row = || {
            ui::list_row(&look, file.path.clone())
                .lead(ui::Lead::Icon(ui::icons::FILE))
                .selected(selected)
                .trailing(ui::chip(
                    &look,
                    if file.conflicted {
                        Tone::Error
                    } else {
                        Tone::Muted
                    },
                    status_name,
                ))
                .on_press(Msg::Files(FilesMsg::ScmSelect(file.path.clone())))
        };
        if is_staged {
            has_staged = true;
            staged = staged
                .push(row())
                .push(ui::btn(&look, Kind::Ghost, "Unstage").on_press(Msg::Files(
                    FilesMsg::ScmAction(ScmAction::Unstage(file.path.clone())),
                )));
        }
        if is_changed {
            has_changes = true;
            changes = changes.push(row()).push(
                row![
                    ui::btn(&look, Kind::Default, "Stage").on_press(Msg::Files(
                        FilesMsg::ScmAction(ScmAction::Stage(file.path.clone()),)
                    )),
                    ui::btn(&look, Kind::DangerQuiet, "Discard…").on_press(Msg::Files(
                        FilesMsg::ScmAction(ScmAction::Discard(file.path.clone()),)
                    )),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            );
        }
    }
    if !has_staged {
        staged = staged.push(ui::empty_line(&look, "No staged changes."));
    }
    if !has_changes {
        changes = changes.push(ui::empty_line(&look, "No working tree changes."));
    }
    body = body
        .push(ui::group_header(
            &look,
            "Staged",
            vec![ui::btn(&look, Kind::Ghost, "Unstage all")
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::UnstageAll)))
                .into()],
        ))
        .push(ui::card(&look, staged))
        .push(ui::group_header(
            &look,
            "Changes",
            vec![ui::btn(&look, Kind::Ghost, "Stage all")
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::StageAll)))
                .into()],
        ))
        .push(ui::card(&look, changes));
    body = body.push(
        ui::field(&look, "Commit message", &state.commit_message)
            .label("Commit message")
            .on_input(|value| Msg::Files(FilesMsg::ScmMessage(value))),
    );
    body = body.push(
        ui::btn(&look, Kind::Primary, "Commit staged changes")
            .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Commit))),
    );
    body = body.push(
        row![
            ui::btn(&look, Kind::Default, "Push").on_press_maybe(
                (status.info.upstream.is_some() && status.info.ahead > 0)
                    .then_some(Msg::Files(FilesMsg::ScmAction(ScmAction::Push)))
            ),
            ui::btn(&look, Kind::Default, "Pull").on_press_maybe(
                (status.info.upstream.is_some() && status.info.behind > 0)
                    .then_some(Msg::Files(FilesMsg::ScmAction(ScmAction::Pull)))
            ),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    );
    body = body.push(ui::section(
        &look,
        "Dirty report",
        None,
        column![
            ui::btn(&look, Kind::Default, "Refresh dirty report")
                .on_press(Msg::Files(FilesMsg::ScmDirtyReport)),
            state.dirty_report.as_ref().map_or_else(
                || ui::empty_line(&look, "Loading dirty report…"),
                |report| ui::t(
                    &look,
                    Role::Body,
                    format!(
                        "{} modified files · {}{} new files · {}{}",
                        report.modified,
                        report.untracked,
                        if report.capped { "+" } else { "" },
                        format_size(report.bytes),
                        if report.capped { " (over limit)" } else { "" }
                    )
                )
                .into(),
            ),
        ],
    ));
    if !state.untracked_folders.is_empty() {
        let mut folders = column![].spacing(ui::tokens::SP2);
        for folder in &state.untracked_folders {
            folders = folders.push(
                row![
                    ui::t(
                        &look,
                        Role::Body,
                        format!(
                            "{} · {}{} files · {}{}",
                            folder.path,
                            folder.files,
                            if folder.capped { "+" } else { "" },
                            format_size(folder.bytes),
                            if folder.capped { " (over limit)" } else { "" }
                        )
                    ),
                    ui::btn(&look, Kind::Default, "Add to .gitignore").on_press(Msg::Files(
                        FilesMsg::ScmIgnoreFolder(folder.path.trim_end_matches('/').to_string())
                    )),
                ]
                .spacing(ui::tokens::SP2)
                .wrap(),
            );
        }
        body = body.push(ui::section(&look, "Untracked folders", None, folders));
    }
    let mut session_rows = column![].spacing(ui::tokens::SP2);
    if let Some(status) = &state.since_status {
        for file in &status.info.files {
            session_rows = session_rows.push(
                ui::list_row(&look, file.path.clone())
                    .meta(if file.untracked {
                        "New since baseline"
                    } else {
                        "Changed since baseline"
                    })
                    .on_press(Msg::Files(FilesMsg::ScmSinceSelect(file.path.clone()))),
            );
        }
        if status.info.files.is_empty() {
            session_rows = session_rows.push(ui::empty_line(
                &look,
                "No files changed since the baseline.",
            ));
        }
        if let Some(diff) = &state.since_diff {
            session_rows = session_rows.push(diff_view(diff, None, true, &look));
        }
    }
    body = body.push(ui::section(
        &look,
        "Changes since session baseline",
        None,
        session_rows,
    ));
    body = body.push(
        row![
            ui::btn(&look, Kind::Default, "Fetch")
                .on_press(Msg::Files(FilesMsg::ScmQuick(ScmQuickAction::Fetch))),
            ui::btn(&look, Kind::Default, "Stash")
                .on_press(Msg::Files(FilesMsg::ScmQuick(ScmQuickAction::Stash))),
            ui::btn(&look, Kind::Default, "Apply last stash")
                .on_press(Msg::Files(FilesMsg::ScmQuick(ScmQuickAction::StashPop))),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    );
    body = body.push(
        ui::field(&look, "Branch name", &state.branch_name)
            .label("Branch name")
            .on_input(|value| Msg::Files(FilesMsg::ScmBranchName(value))),
    );
    let branch_buttons = state
        .branches
        .iter()
        .map(|branch| {
            let label = if branch.current {
                format!("{} · current", branch.name)
            } else if branch.remote {
                format!("{} · remote", branch.name)
            } else {
                branch.name.clone()
            };
            ui::btn(&look, Kind::Default, label)
                .on_press(Msg::Files(FilesMsg::ScmQuick(ScmQuickAction::Switch(
                    branch.clone(),
                ))))
                .into()
        })
        .collect();
    body = body.push(ui::group_header(&look, "Branches", branch_buttons));
    body = body.push(
        row![
            ui::btn(&look, Kind::Default, "Refresh branches")
                .on_press(Msg::Files(FilesMsg::ScmBranches)),
            ui::btn(&look, Kind::Default, "Create and switch").on_press(Msg::Files(
                FilesMsg::ScmQuick(ScmQuickAction::Create(state.branch_name.clone()))
            )),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    );
    body = body.push(ui::section(
        &look,
        "Replace in files",
        None,
        column![
            ui::field(&look, "Find", &app.files.search.query)
                .label("Find")
                .on_input(|value| Msg::Files(FilesMsg::SearchText(value))),
            row![
                search_toggle(
                    "Aa",
                    app.files.search.match_case,
                    SearchOption::MatchCase,
                    &look
                ),
                search_toggle(
                    "ab",
                    app.files.search.whole_word,
                    SearchOption::WholeWord,
                    &look
                ),
                search_toggle(".*", app.files.search.regex, SearchOption::Regex, &look),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
            ui::field(
                &look,
                "Files to include, e.g. *.ts, src/**",
                &app.files.search.include
            )
            .label("Files to include")
            .on_input(|value| Msg::Files(FilesMsg::SearchIncludeText(value))),
            ui::field(&look, "Replace with", &state.replacement)
                .label("Replace with")
                .on_input(|value| Msg::Files(FilesMsg::ScmReplacement(value))),
            ui::btn(&look, Kind::Default, "Preview replacements")
                .on_press(Msg::Files(FilesMsg::ScmReplacePreview)),
        ],
    ));
    if let Some(preview) = &state.replace_preview {
        body = body.push(ui::t(
            &look,
            Role::Secondary,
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
                ui::list_row(&look, file.path.clone()).meta(format!("{} matches", file.matches)),
            );
        }
        if preview.truncated {
            body = body.push(ui::callout(
                &look,
                ui::Severity::Warning,
                "Narrow the search before replacing all matching files.",
                None,
            ));
        } else {
            body = body.push(
                ui::btn(&look, Kind::Primary, "Replace all")
                    .on_press(Msg::Files(FilesMsg::ScmReplaceAll)),
            );
        }
    }
    body = body.push(
        ui::btn(
            &look,
            Kind::Default,
            if state.inline {
                "Show side by side"
            } else {
                "Show inline"
            },
        )
        .on_press(Msg::Files(FilesMsg::ScmLayout)),
    );
    if let Some(diff) = &state.diff {
        body = body.push(diff_view(
            diff,
            state.selected.as_deref(),
            state.inline,
            &look,
        ));
    } else if state.selected.is_some() {
        body = body.push(ui::empty_line(&look, "No text diff is available."));
    } else {
        body = body.push(ui::empty_line(&look, "Select a file to see its changes."));
    }
    if let Some(path) = state.selected.as_deref() {
        let mut history = column![ui::btn(
            &look,
            Kind::Default,
            if state.history_busy {
                "Loading file history…"
            } else {
                "Refresh file history"
            }
        )
        .on_press(Msg::Files(FilesMsg::ScmHistoryLoad(path.to_string())))]
        .spacing(ui::tokens::SP2);
        for commit in &state.history {
            history = history.push(
                ui::list_row(&look, format!("{} · {}", commit.short, commit.subject))
                    .meta(commit.author.clone())
                    .on_press(Msg::Files(FilesMsg::ScmCommitLoad(
                        commit.hash.clone(),
                        path.to_string(),
                    ))),
            );
        }
        if let Some(detail) = &state.commit_detail {
            history = history.push(ui::card(
                &look,
                column![
                    ui::t(
                        &look,
                        Role::Body,
                        format!("{} · {}", detail.author, commit_date(detail.authored_at))
                    ),
                    ui::t(
                        &look,
                        Role::Secondary,
                        format!(
                            "Parents: {}",
                            if detail.parents.is_empty() {
                                "None".to_string()
                            } else {
                                detail.parents.join(", ")
                            }
                        )
                    ),
                    ui::t(
                        &look,
                        Role::Secondary,
                        format!(
                            "Branch: {}",
                            if detail.branches.is_empty() {
                                "None".to_string()
                            } else {
                                detail.branches.join(", ")
                            }
                        )
                    ),
                    ui::t(
                        &look,
                        Role::Secondary,
                        format!(
                            "Refs: {}",
                            if detail.refs.is_empty() {
                                "None".to_string()
                            } else {
                                detail.refs.join(", ")
                            }
                        )
                    ),
                    ui::t(
                        &look,
                        Role::Secondary,
                        format!(
                            "{} files · +{} −{}",
                            detail.files_changed, detail.added, detail.removed
                        )
                    ),
                    detail
                        .files
                        .iter()
                        .fold(column![].spacing(ui::tokens::SP1), |rows, file| {
                            let counts = match (file.added, file.removed) {
                                (Some(added), Some(removed)) => format!("+{added} −{removed}"),
                                _ => "binary".to_string(),
                            };
                            rows.push(ui::t(
                                &look,
                                Role::Secondary,
                                format!("{} · {counts}", file.path),
                            ))
                        }),
                    ui::t(&look, Role::Body, detail.message.clone()),
                    if detail.diff.is_empty() {
                        ui::empty_line(&look, "No file diff is available for this commit.")
                    } else {
                        ui::card(&look, ui::t(&look, Role::MonoSm, detail.diff.clone())).into()
                    },
                    if detail.binary {
                        ui::empty_line(&look, "Binary file; no text diff is available.")
                    } else if let Some(text) = &detail.text {
                        ui::card(&look, ui::t(&look, Role::MonoSm, text.clone())).into()
                    } else {
                        ui::empty_line(&look, "This file is binary or too large to preview.")
                    },
                    ui::t(
                        &look,
                        Role::Secondary,
                        if detail.truncated {
                            "The diff is shortened to keep the view responsive."
                        } else {
                            "File snapshot at this commit."
                        }
                    ),
                ]
                .spacing(ui::tokens::SP2),
            ));
        }
        body = body.push(ui::section(&look, "File history", None, history));
    }
    let screen = ui::page(&look, body);
    if let Some((path, _)) = &state.pending_hunk {
        let dialog = ui::confirm(
            &look,
            ui::Verb::Discard,
            "change in",
            path,
            "This reverts the selected change in the working file.",
            Msg::Files(FilesMsg::ScmHunkConfirm(true)),
            Msg::Files(FilesMsg::ScmHunkConfirm(false)),
        );
        return ui::modal(
            &look,
            screen,
            dialog,
            Msg::Files(FilesMsg::ScmHunkConfirm(false)),
        );
    }
    screen
}

/// The question asked before switching branch over uncommitted changes, when one is waiting.
pub(super) fn switch_dialog<'a>(state: &'a ScmState, look: &Look) -> Option<Element<'a, Msg>> {
    let branch = state.pending_switch.as_ref()?;
    let dialog = ui::dialog_frame(
            look,
            format!("Stash your changes to switch to {}?", branch.name),
            column![
                ui::t(look, Role::Body, "You can't switch branches with uncommitted changes. Stash them first, and bring them back later with Apply last stash."),
                state.dirty_report.as_ref().map_or_else(
                    || ui::empty_line(look, "Loading dirty report…"),
                    |report| ui::t(look, Role::Body, format!("{} modified files · {}{} new files · {}{}", report.modified, report.untracked, if report.capped { "+" } else { "" }, format_size(report.bytes), if report.capped { " (over limit)" } else { "" })).into(),
                ),
                row![
                    ui::toggle(look, state.switch_untracked, |value| Msg::Files(FilesMsg::ScmSwitchUntracked(value))),
                    ui::t(look, Role::Body, "Also stash new files"),
                ].spacing(ui::tokens::SP2)
            ].spacing(ui::tokens::SP3).into(),
            vec![
                ui::btn(look, Kind::Default, "Cancel")
                    .on_press(Msg::Files(FilesMsg::ScmSwitchConfirm(false))).into(),
                ui::btn(look, Kind::Primary, format!("Stash changes and switch to {}", branch.name))
                    .on_press(Msg::Files(FilesMsg::ScmSwitchConfirm(true))).into(),
            ],
        );
    Some(ui::dialog_layer(look, dialog))
}

fn search_toggle(
    label: &'static str,
    selected: bool,
    option: SearchOption,
    look: &Look,
) -> Element<'static, Msg> {
    ui::chip(
        look,
        if selected { Tone::Accent } else { Tone::Muted },
        label,
    )
    .on_press(Msg::Files(FilesMsg::SearchToggle(option)))
    .into()
}

fn diff_view(
    diff: &ScmDiff,
    path: Option<&str>,
    inline: bool,
    look: &Look,
) -> Element<'static, Msg> {
    let mut lines = column![].spacing(ui::tokens::SP1);
    if inline {
        for line in dawsha_editor::inline_diff(&diff.base, &diff.current) {
            let marker = match line.change {
                dawsha_editor::LineChange::Added => "+",
                dawsha_editor::LineChange::Removed => "−",
                _ => " ",
            };
            lines = lines.push(ui::t(look, Role::MonoSm, format!("{marker} {}", line.text)));
        }
    } else {
        for line in dawsha_editor::side_by_side(&diff.base, &diff.current) {
            let left = line.left.map_or_else(String::new, |(number, text)| {
                format!("{}  {text}", number + 1)
            });
            let right = line.right.map_or_else(String::new, |(number, text)| {
                format!("{}  {text}", number + 1)
            });
            lines = lines.push(ui::t(look, Role::MonoSm, format!("{left:<48} │ {right}")));
        }
    }
    let mut body = column![ui::card(look, lines)].spacing(ui::tokens::SP2);
    if let Some(path) = path {
        for (index, hunk) in diff.hunks.iter().enumerate() {
            let preview = hunk
                .patch
                .lines()
                .skip(1)
                .take(12)
                .collect::<Vec<_>>()
                .join("\n");
            body = body.push(ui::card(
                look,
                column![
                    ui::t(look, Role::MonoSm, preview),
                    row![
                        ui::btn(look, Kind::Default, "Stage hunk").on_press(Msg::Files(
                            FilesMsg::ScmHunkAction(path.to_string(), index, true)
                        )),
                        ui::btn(look, Kind::DangerQuiet, "Revert hunk…").on_press(Msg::Files(
                            FilesMsg::ScmHunkAction(path.to_string(), index, false)
                        )),
                    ]
                    .spacing(ui::tokens::SP2)
                    .wrap(),
                ]
                .spacing(ui::tokens::SP2),
            ));
        }
    }
    ui::card(look, body).into()
}
