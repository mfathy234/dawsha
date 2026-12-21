//! Source control panel for changed files, safe Git actions, and text diffs.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ScmAction, ScmDiff};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Length};

/// Draws the Files source control panel.
pub(super) fn source_control(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.files.scm;
    let mut body = column![row![
        text("Source control").size(16).color(p.text),
        button(text("Refresh").size(12)).on_press(Msg::Files(FilesMsg::ScmRefresh)),
    ]
    .spacing(8),]
    .spacing(8);
    if let Some(notice) = &state.notice {
        body = body.push(text(notice).size(12).color(p.text2));
    }
    let Some(status) = &state.status else {
        return container(
            body.push(
                text(if state.busy {
                    "Loading changes…"
                } else {
                    "No repository status loaded."
                })
                .size(13)
                .color(p.text2),
            ),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12)
        .into();
    };
    let mut files = column![].spacing(4);
    for file in &status.info.files {
        let selected = state.selected.as_deref() == Some(file.path.as_str());
        let staged = file.index != '.';
        let changed = file.worktree != '.' || file.untracked;
        let mut actions = row![button(text("Open diff").size(11))
            .on_press(Msg::Files(FilesMsg::ScmSelect(file.path.clone())))]
        .spacing(5);
        if staged {
            actions = actions.push(button(text("Unstage").size(11)).on_press(Msg::Files(
                FilesMsg::ScmAction(ScmAction::Unstage(file.path.clone())),
            )));
        }
        if changed {
            actions =
                actions
                    .push(
                        button(text("Stage").size(11)).on_press(Msg::Files(FilesMsg::ScmAction(
                            ScmAction::Stage(file.path.clone()),
                        ))),
                    )
                    .push(button(text("Discard…").size(11)).on_press(Msg::Files(
                        FilesMsg::ScmAction(ScmAction::Discard(file.path.clone())),
                    )));
        }
        files = files.push(
            container(
                column![
                    text(format!(
                        "{}  {}{}",
                        if file.conflicted {
                            "Conflict"
                        } else if file.untracked {
                            "New"
                        } else {
                            "Changed"
                        },
                        if staged { "staged " } else { "" },
                        file.path
                    ))
                    .size(12)
                    .color(if selected { p.accent } else { p.text }),
                    actions
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding(7),
        );
    }
    if status.info.files.is_empty() {
        files = files.push(text("No changed files.").size(13).color(p.text2));
    }
    let list = scrollable(files).height(Length::Fixed(190.0));
    let mut content = body
        .push(
            text(format!(
                "Branch: {}",
                status.info.branch.as_deref().unwrap_or("detached")
            ))
            .size(12)
            .color(p.text2),
        )
        .push(list);
    content = content.push(
        text_input("Commit message", &state.commit_message)
            .on_input(|value| Msg::Files(FilesMsg::ScmMessage(value)))
            .padding(7),
    );
    content = content
        .push(text("Replace in files").size(14).color(p.text))
        .push(
            text_input("Find", &app.files.search.query)
                .on_input(|value| Msg::Files(FilesMsg::SearchText(value)))
                .padding(7),
        )
        .push(
            text_input("Replace with", &state.replacement)
                .on_input(|value| Msg::Files(FilesMsg::ScmReplacement(value)))
                .padding(7),
        )
        .push(
            button(text("Preview replacements").size(12))
                .on_press(Msg::Files(FilesMsg::ScmReplacePreview)),
        );
    if let Some(preview) = &state.replace_preview {
        content = content.push(
            text(format!(
                "{} file{} to change{}",
                preview.files.len(),
                if preview.files.len() == 1 { "" } else { "s" },
                if preview.truncated {
                    " (preview limited)"
                } else {
                    ""
                }
            ))
            .size(12)
            .color(p.text2),
        );
        for file in &preview.files {
            content = content.push(
                text(format!("{}  ({} matches)", file.path, file.matches))
                    .size(11)
                    .color(p.text),
            );
        }
        if preview.truncated {
            content = content.push(
                text("Narrow the search before replacing all matching files.")
                    .size(12)
                    .color(p.text2),
            );
        } else {
            content = content.push(
                button(text("Replace all").size(12)).on_press(Msg::Files(FilesMsg::ScmReplaceAll)),
            );
        }
    }
    content = content.push(
        button(text("Commit staged changes").size(12))
            .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Commit))),
    );
    content = content.push(
        button(
            text(if state.inline {
                "Show side by side"
            } else {
                "Show inline"
            })
            .size(12),
        )
        .on_press(Msg::Files(FilesMsg::ScmLayout)),
    );
    if let Some(diff) = &state.diff {
        content = content.push(diff_view(diff, state.inline, p));
    } else if state.selected.is_some() {
        content = content.push(text("No text diff is available.").size(12).color(p.text2));
    } else {
        content = content.push(
            text("Select a file to see its changes.")
                .size(12)
                .color(p.text2),
        );
    }
    container(scrollable(content).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12)
        .into()
}

fn diff_view(diff: &ScmDiff, inline: bool, p: Palette) -> Element<'static, Msg> {
    let mut lines = column![].spacing(1);
    if inline {
        for line in dawsha_editor::inline_diff(&diff.base, &diff.current) {
            let marker = match line.change {
                dawsha_editor::LineChange::Added => "+",
                dawsha_editor::LineChange::Removed => "−",
                _ => " ",
            };
            lines = lines.push(
                text(format!("{marker} {}", line.text))
                    .size(11)
                    .color(p.text),
            );
        }
    } else {
        for line in dawsha_editor::side_by_side(&diff.base, &diff.current) {
            let left = line.left.map_or_else(String::new, |(number, text)| {
                format!("{}  {text}", number + 1)
            });
            let right = line.right.map_or_else(String::new, |(number, text)| {
                format!("{}  {text}", number + 1)
            });
            lines = lines.push(text(format!("{left:<48} │ {right}")).size(11).color(p.text));
        }
    }
    scrollable(lines).height(Length::Fill).into()
}
