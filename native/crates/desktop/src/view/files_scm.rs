//! The Files source control panel and its file diffs.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ScmAction, ScmDiff, SearchOption};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Tone};
use iced::widget::{column, row};
use iced::Element;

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
            ui::btn(&look, Kind::Default, "Push")
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Push))),
            ui::btn(&look, Kind::Default, "Pull")
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Pull))),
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
        body = body.push(diff_view(diff, state.inline, &look));
    } else if state.selected.is_some() {
        body = body.push(ui::empty_line(&look, "No text diff is available."));
    } else {
        body = body.push(ui::empty_line(&look, "Select a file to see its changes."));
    }
    ui::page(&look, body)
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

fn diff_view(diff: &ScmDiff, inline: bool, look: &Look) -> Element<'static, Msg> {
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
    ui::card(look, lines).into()
}
