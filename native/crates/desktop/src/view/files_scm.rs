//! The Files source control panel and its file diffs.

use super::widgets::{control, danger, primary};
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ScmAction, ScmDiff, SearchOption};
use crate::theme::Palette;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Element, Length, Padding};

/// Draws the Files source control panel.
pub(super) fn source_control(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.files.scm;
    let mut body = column![row![
        text("Source control").size(16).color(p.text),
        Space::new().width(Length::Fill),
        button(text("Refresh").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
            .on_press(Msg::Files(FilesMsg::ScmRefresh)),
    ]
    .spacing(6)
    .wrap(),]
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

    let mut staged_files = column![].spacing(4);
    let mut changed_files = column![].spacing(4);
    let mut has_staged = false;
    let mut has_changed = false;
    for file in &status.info.files {
        let selected = state.selected.as_deref() == Some(file.path.as_str());
        let staged = file.index != '.';
        let changed = file.worktree != '.' || file.untracked;
        let label = format!(
            "{}  {}",
            if file.conflicted {
                "Conflict"
            } else if file.untracked {
                "New"
            } else {
                "Changed"
            },
            file.path
        );
        let title = button(
            text(label)
                .size(12)
                .color(if selected { p.accent } else { p.text }),
        )
        .padding(Padding::from([4.0, 10.0]))
        .style(move |_, status| control(p, status, selected))
        .on_press(Msg::Files(FilesMsg::ScmSelect(file.path.clone())));
        if staged {
            has_staged = true;
            staged_files = staged_files.push(
                container(
                    column![
                        button(
                            text(format!(
                                "{}  {}",
                                if file.conflicted {
                                    "Conflict"
                                } else if file.untracked {
                                    "New"
                                } else {
                                    "Changed"
                                },
                                file.path
                            ))
                            .size(12)
                            .color(if selected {
                                p.accent
                            } else {
                                p.text
                            })
                        )
                        .padding(Padding::from([4.0, 10.0]))
                        .style(move |_, status| control(p, status, selected))
                        .on_press(Msg::Files(FilesMsg::ScmSelect(file.path.clone()))),
                        button(text("Unstage").size(12))
                            .padding(Padding::from([4.0, 10.0]))
                            .style(move |_, s| control(p, s, false))
                            .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Unstage(
                                file.path.clone()
                            )))),
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .padding(7),
            );
        }
        if changed {
            has_changed = true;
            changed_files = changed_files.push(
                container(
                    column![
                        title,
                        row![
                            button(text("Stage").size(12))
                                .padding(Padding::from([4.0, 10.0]))
                                .style(move |_, s| control(p, s, false))
                                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Stage(
                                    file.path.clone()
                                )))),
                            button(text("Discard…").size(12))
                                .padding(Padding::from([4.0, 10.0]))
                                .style(move |_, s| danger(p, s))
                                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Discard(
                                    file.path.clone()
                                )))),
                        ]
                        .spacing(6)
                        .wrap(),
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .padding(7),
            );
        }
    }
    if !has_staged {
        staged_files = staged_files.push(text("No staged changes.").size(12).color(p.text2));
    }
    if !has_changed {
        changed_files =
            changed_files.push(text("No working tree changes.").size(12).color(p.text2));
    }
    let list = column![
        row![
            text("Staged").size(13).color(p.text),
            Space::new().width(Length::Fill),
            button(text("Unstage all").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::UnstageAll)))
        ]
        .spacing(6)
        .wrap(),
        scrollable(staged_files).height(Length::Fixed(115.0)),
        row![
            text("Changes").size(13).color(p.text),
            Space::new().width(Length::Fill),
            button(text("Stage all").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::StageAll)))
        ]
        .spacing(6)
        .wrap(),
        scrollable(changed_files).height(Length::Fixed(115.0)),
    ]
    .spacing(5);
    let mut content = body
        .push(
            text(format!(
                "Branch: {}",
                status.info.branch.as_deref().unwrap_or("detached")
            ))
            .size(12)
            .color(p.text2),
        )
        .push(list)
        .push(
            text_input("Commit message", &state.commit_message)
                .on_input(|value| Msg::Files(FilesMsg::ScmMessage(value)))
                .padding(7),
        )
        .push(text("Replace in files").size(14).color(p.text))
        .push(
            text_input("Find", &app.files.search.query)
                .on_input(|value| Msg::Files(FilesMsg::SearchText(value)))
                .padding(7),
        )
        .push(
            row![
                search_toggle(
                    "Aa",
                    app.files.search.match_case,
                    SearchOption::MatchCase,
                    p
                ),
                search_toggle(
                    "ab",
                    app.files.search.whole_word,
                    SearchOption::WholeWord,
                    p
                ),
                search_toggle(".*", app.files.search.regex, SearchOption::Regex, p),
            ]
            .spacing(6)
            .wrap(),
        )
        .push(
            text_input(
                "Files to include, e.g. *.ts, src/**",
                &app.files.search.include,
            )
            .on_input(|value| Msg::Files(FilesMsg::SearchIncludeText(value)))
            .padding(7),
        )
        .push(
            text_input("Replace with", &state.replacement)
                .on_input(|value| Msg::Files(FilesMsg::ScmReplacement(value)))
                .padding(7),
        )
        .push(
            button(text("Preview replacements").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| primary(p, s))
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
                button(text("Replace all").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| primary(p, s))
                    .on_press(Msg::Files(FilesMsg::ScmReplaceAll)),
            );
        }
    }
    content = content
        .push(
            button(text("Commit staged changes").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| primary(p, s))
                .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Commit))),
        )
        .push(
            row![
                button(text("Push").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Push))),
                button(text("Pull").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(FilesMsg::ScmAction(ScmAction::Pull))),
            ]
            .spacing(6)
            .wrap(),
        )
        .push(
            button(
                text(if state.inline {
                    "Show side by side"
                } else {
                    "Show inline"
                })
                .size(12),
            )
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| control(p, s, false))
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

fn search_toggle(
    label: &'static str,
    selected: bool,
    option: SearchOption,
    p: Palette,
) -> Element<'static, Msg> {
    button(
        text(if selected {
            format!("{label} ✓")
        } else {
            label.to_string()
        })
        .size(12),
    )
    .on_press(Msg::Files(FilesMsg::SearchToggle(option)))
    .style(move |_, status| control(p, status, selected))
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
