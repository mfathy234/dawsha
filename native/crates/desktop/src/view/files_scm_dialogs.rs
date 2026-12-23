//! The Source control dialogs: commit, new branch, one commit's details, discarding a change and
//! stashing before a switch.

use super::{counts, letter, scm};

#[path = "files_scm_commit.rs"]
mod commit_view;
use crate::app::Msg;
use crate::files_ui::{CommitDraft, FilesMsg, ScmState, ScmUi};
use crate::ui::{self, Ink, Kind, Look, Role};
use chrono::{DateTime, Local, Utc};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

pub(super) fn format_size(bytes: u64) -> String {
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

/// The Source control dialog that is open, if any.
pub(in super::super) fn scm_dialog(state: &ScmState, look: &Look) -> Option<Element<'static, Msg>> {
    if let Some((path, hunk)) = &state.pending_hunk {
        let [_, _, start, count] = hunk.coordinates;
        let place = match count {
            0 => format!("{path}, after line {start}"),
            1 => format!("{path}, line {start}"),
            _ => format!("{path}, lines {start}\u{2013}{}", start + count - 1),
        };
        return Some(ui::dialog_layer(
            look,
            ui::confirm(
                look,
                ui::Verb::Discard,
                "change",
                &place,
                "This reverts the selected change in the working file.",
                Msg::Files(FilesMsg::ScmHunkConfirm(true)),
                Msg::Files(FilesMsg::ScmHunkConfirm(false)),
            ),
        ));
    }
    if let Some((_, place)) = &state.panel.pending_delete {
        return Some(ui::dialog_layer(
            look,
            ui::confirm(
                look,
                ui::Verb::Delete,
                "comment",
                place,
                "This comment is removed from the review.",
                scm(ScmUi::CommentDeleteConfirm(true)),
                scm(ScmUi::CommentDeleteConfirm(false)),
            ),
        ));
    }
    if let Some(paths) = &state.discard_many {
        return Some(ui::dialog_layer(look, discard_dialog(look, state, paths)));
    }
    if let Some(commit) = &state.panel.commit {
        return Some(ui::dialog_layer(look, commit_dialog(look, state, commit)));
    }
    if state.panel.new_branch {
        return Some(ui::dialog_layer(
            look,
            branch_dialog(look, &state.branch_name),
        ));
    }
    state.commit_detail.as_ref().map(|detail| {
        ui::dialog_layer(
            look,
            commit_view::details_dialog(look, detail, &state.panel),
        )
    })
}

fn commit_dialog(look: &Look, state: &ScmState, commit: &CommitDraft) -> Element<'static, Msg> {
    let files = state
        .status
        .as_ref()
        .map(|status| status.info.files.as_slice())
        .unwrap_or_default();
    let mut list = column![].spacing(ui::tokens::SP1);
    let mut chosen = 0;
    for file in files {
        let included = !commit.excluded.contains(&file.path);
        chosen += usize::from(included);
        let path = file.path.clone();
        let (code, ink) = letter(file);
        let mut line = row![
            ui::check(look, "", included, move |_| scm(ScmUi::CommitTick(
                path.clone()
            ))),
            container(ui::fit_line(
                look,
                Role::Secondary,
                Ink::Text,
                format!("\u{200E}{}", file.path)
            ))
            .width(Length::Fill)
            .clip(true)
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center)
        .padding([0.0, ui::tokens::SP2])
        .height(Length::Fixed(26.0));
        if let Some(counts) = counts(look, file) {
            line = line.push(counts);
        }
        line = line.push(ui::tc(look, Role::MonoSm, ink, code.to_string()));
        list = list.push(line);
    }
    let count = files.len();
    let list: Element<'static, Msg> = if count > 7 {
        container(ui::scroll(look, list))
            .height(Length::Fixed(200.0))
            .into()
    } else {
        list.into()
    };
    let label = match chosen {
        1 => "Commit 1 file".to_string(),
        many => format!("Commit {many} files"),
    };
    let mut message = ui::field(look, "Commit message", commit.message.clone()).label("Message");
    if !commit.busy {
        message = message
            .on_input(|text| scm(ScmUi::CommitMessage(text)))
            .on_submit(scm(ScmUi::CommitRun));
    }
    let info = state.status.as_ref().map(|status| &status.info);
    let upstream = info.is_some_and(|info| info.upstream.is_some());
    let mut body =
        column![ui::t(look, Role::DialogTitle, "Commit changes")].spacing(ui::tokens::SP2);
    if let Some(info) = info {
        let tracking = match &info.upstream {
            Some(upstream) => format!(
                "{upstream} \u{00b7} {} ahead, {} behind",
                info.ahead, info.behind
            ),
            None => "no upstream".to_string(),
        };
        body = body.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            format!(
                "on {} \u{00b7} {tracking}",
                info.branch.as_deref().unwrap_or("detached HEAD")
            ),
        ));
    }
    body = body
        .push(message)
        .push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Files to include",
        ))
        .push(list);
    if let Some(error) = &commit.error {
        body = body.push(ui::callout(
            look,
            ui::Severity::Error,
            if commit.unpushed {
                error.clone()
            } else {
                format!("Not committed. {error}")
            },
            None,
        ));
    }
    let ready = !commit.busy && chosen > 0;
    let commit_only = if upstream {
        Kind::Default
    } else {
        Kind::Primary
    };
    let commit_label = if commit.busy {
        "Committing\u{2026}".to_string()
    } else {
        label
    };
    let close = if commit.unpushed { "Close" } else { "Cancel" };
    let mut actions = row![
        ui::btn(look, Kind::DangerQuiet, "Discard\u{2026}")
            .on_press_maybe(ready.then(|| scm(ScmUi::DiscardTicked))),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, close)
            .on_press_maybe((!commit.busy).then(|| scm(ScmUi::CommitClose))),
    ]
    .spacing(ui::tokens::SP2);
    if commit.unpushed {
        // The commit is made, so all that is left is the push.
        let label = if commit.busy {
            "Pushing\u{2026}"
        } else {
            "Push again"
        };
        actions = actions.push(
            ui::btn(look, Kind::Primary, label)
                .on_press_maybe((!commit.busy).then(|| scm(ScmUi::PushAgain))),
        );
    } else {
        actions = actions.push(
            ui::btn(look, commit_only, commit_label)
                .on_press_maybe(ready.then(|| scm(ScmUi::CommitRun))),
        );
        if upstream {
            actions = actions.push(
                ui::btn(look, Kind::Primary, "Commit and push")
                    .on_press_maybe(ready.then(|| scm(ScmUi::CommitPushRun))),
            );
        }
    }
    body = body.push(actions);
    ui::dialog_card(look, 560.0, body)
}

/// The question about several files: each is named, and the button says how many.
fn discard_dialog(look: &Look, state: &ScmState, paths: &[String]) -> Element<'static, Msg> {
    let label = match paths {
        [path] => format!("Discard {path}"),
        many => format!("Discard {} files", many.len()),
    };
    let new: Vec<&str> = state
        .status
        .iter()
        .flat_map(|status| &status.info.files)
        .filter(|file| file.untracked && paths.contains(&file.path))
        .map(|file| file.path.as_str())
        .collect();
    let tail = if new.is_empty() {
        "Your changes in these files will be lost.".to_string()
    } else {
        format!(
            "Untracked files will be deleted from disk: {}. Tracked files go back to the last commit.",
            new.join(", ")
        )
    };
    let mut names = column![].spacing(ui::tokens::SP1);
    for path in paths {
        names = names.push(ui::tc(
            look,
            Role::MonoSm,
            Ink::Text,
            format!("\u{200E}{path}"),
        ));
    }
    let names: Element<'static, Msg> = if paths.len() > 8 {
        container(ui::scroll(look, names))
            .height(Length::Fixed(180.0))
            .into()
    } else {
        names.into()
    };
    let heading = if paths.len() == 1 { "File:" } else { "Files:" };
    let body = column![
        ui::tc(look, Role::Secondary, Ink::Text2, heading),
        names,
        ui::tc(look, Role::Secondary, Ink::Text2, tail),
    ]
    .spacing(ui::tokens::SP2);
    ui::dialog_frame(
        look,
        label.clone(),
        body.into(),
        vec![
            ui::btn(look, Kind::Ghost, "Cancel")
                .on_press(Msg::Files(FilesMsg::ScmDiscardConfirm(false)))
                .into(),
            ui::btn(look, Kind::Danger, label)
                .on_press(Msg::Files(FilesMsg::ScmDiscardConfirm(true)))
                .into(),
        ],
    )
}

fn branch_dialog(look: &Look, name: &str) -> Element<'static, Msg> {
    let problem = crate::worktree_picker::branch_name_problem(name.trim());
    let field = ui::field(look, "Branch name", name.to_string())
        .label("Branch name")
        .id(crate::files_ui::branch_field_id())
        .help("Created from the current commit and switched to.")
        .error(problem.filter(|_| !name.is_empty()).map(str::to_string))
        .on_input(|value| Msg::Files(FilesMsg::ScmBranchName(value)))
        .on_submit(scm(ScmUi::NewBranchCreate));
    ui::dialog_frame(
        look,
        "New branch",
        field.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(scm(ScmUi::NewBranch(false)))
                .into(),
            ui::btn(look, Kind::Primary, "Create branch")
                .on_press_maybe(problem.is_none().then(|| scm(ScmUi::NewBranchCreate)))
                .into(),
        ],
    )
}

/// The question asked before switching branch over uncommitted changes, when one is waiting.
pub(in super::super) fn switch_dialog<'a>(
    state: &'a ScmState,
    look: &Look,
) -> Option<Element<'a, Msg>> {
    let branch = state.pending_switch.as_ref()?;
    let dialog = ui::dialog_frame(
        look,
        format!("Stash your changes to switch to {}?", branch.name),
        column![
            ui::t(look, Role::Body, "You can't switch branches with uncommitted changes. Stash them first, and bring them back later with Apply last stash."),
            state.dirty_report.as_ref().map_or_else(
                || ui::empty_line(look, "Counting your changes\u{2026}"),
                |report| ui::t(look, Role::Body, format!("{} modified files \u{00b7} {}{} new files \u{00b7} {}{}", report.modified, report.untracked, if report.capped { "+" } else { "" }, format_size(report.bytes), if report.capped { " (over limit)" } else { "" })).into(),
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
