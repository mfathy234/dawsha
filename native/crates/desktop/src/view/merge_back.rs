//! The Merge back dialog and the confirmation that removes its worktree.

use crate::app::merge_back::{MergeDialog, MergeMsg};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::worktrees_ui::folder_name;
use dawsha_workspace::{merge_refusal, MergeFile, MergeOverview};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

const WIDTH: f32 = 600.0;
const LIST_HEIGHT: f32 = 260.0;

fn act(message: MergeMsg) -> Msg {
    Msg::Merge(message)
}

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

fn summary(overview: &MergeOverview) -> String {
    let into = overview.base.as_deref().unwrap_or("the main folder");
    let added: u64 = overview.files.iter().filter_map(|file| file.added).sum();
    let removed: u64 = overview.files.iter().filter_map(|file| file.removed).sum();
    format!(
        "{} into {into}: {}, {}, +{added} −{removed}",
        overview.branch,
        plural(overview.ahead, "commit"),
        plural(overview.files.len(), "file"),
    )
}

/// A file's name and folder, then its counts.
pub(super) fn file_line(
    look: &Look,
    path: &str,
    trailing: Element<'static, Msg>,
) -> Element<'static, Msg> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    row![
        row![
            ui::line(
                look,
                Role::MonoSm,
                Ink::Text,
                format!("\u{200E}{}", ui::fit_text(name, 36))
            ),
            container(ui::fit_line(
                look,
                Role::MonoSm,
                Ink::Text3,
                ui::fit_text(folder, 30)
            ))
            .width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2)
        .width(Length::Fill),
        trailing,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn counts(look: &Look, added: u64, removed: u64) -> Element<'static, Msg> {
    row![
        ui::line(look, Role::MonoSm, Ink::Done, format!("+{added}")),
        ui::line(look, Role::MonoSm, Ink::Danger, format!("−{removed}")),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn file_row(look: &Look, file: &MergeFile) -> Element<'static, Msg> {
    let trailing = match (file.added, file.removed) {
        (None, None) => ui::line(look, Role::MonoSm, Ink::Text3, "binary").into(),
        (added, removed) => counts(look, added.unwrap_or(0), removed.unwrap_or(0)),
    };
    file_line(look, &file.path, trailing)
}

fn files<'a>(look: &Look, overview: &MergeOverview) -> Element<'a, Msg> {
    if overview.files.is_empty() {
        return ui::empty_line(look, "No committed changes against the main branch yet.");
    }
    let mut list = Column::new().spacing(ui::tokens::SP2);
    for file in &overview.files {
        list = list.push(file_row(look, file));
    }
    ui::scroll_fit(
        look,
        container(list).padding([0.0, ui::tokens::SP2]),
        LIST_HEIGHT,
    )
}

fn commit_box<'a>(look: &Look, dialog: &MergeDialog, dirty: usize) -> Element<'a, Msg> {
    let words = format!(
        "The worktree has {}. A merge leaves them behind.",
        plural(dirty, "uncommitted file")
    );
    let field = ui::field(look, "Commit message", dialog.message.clone())
        .on_input(|text| act(MergeMsg::Message(text)))
        .on_submit(act(MergeMsg::Commit));
    column![
        ui::t(look, Role::Secondary, words),
        row![
            container(field).width(Length::Fill),
            ui::btn(look, Kind::Default, "Commit them first")
                .on_press_maybe((!dialog.busy).then(|| act(MergeMsg::Commit))),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn dialog_view<'a>(look: &Look, dialog: &MergeDialog) -> Element<'a, Msg> {
    let overview = dialog.overview.as_ref();
    let mut body = column![ui::t(look, Role::DialogTitle, "Merge back")].spacing(ui::tokens::SP3);
    // Once all is merged, "0 commits" would read as if nothing had happened.
    let merged = dialog.done.is_some() && overview.is_some_and(|o| o.ahead == 0);
    body = body.push(match overview {
        Some(_) if merged => Element::from(Space::new()),
        Some(overview) => ui::tc(look, Role::Secondary, Ink::Text2, summary(overview)).into(),
        None if dialog.busy => ui::empty_line(look, "Reading the worktree..."),
        None => Element::from(Space::new()),
    });
    if let Some(overview) = overview {
        if !merged {
            body = body.push(files(look, overview));
        }
        if overview.worktree_dirty > 0 {
            body = body.push(commit_box(look, dialog, overview.worktree_dirty));
        }
    }
    if let Some(error) = &dialog.error {
        body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    let notice = dialog
        .done
        .clone()
        // The commit box above already says what is uncommitted in the worktree.
        .or_else(|| {
            overview
                .filter(|o| o.worktree_dirty == 0 || o.base.is_none() || o.base_dirty > 0)
                .and_then(merge_refusal)
        });
    if let Some(notice) = notice {
        body = body.push(ui::t(look, Role::Secondary, notice));
    }
    let ready = !dialog.busy && overview.is_some();
    let merge_label = overview
        .and_then(|overview| overview.base.as_ref())
        .map_or("Merge".to_string(), |base| {
            format!("Merge into {}", ui::fit_text(base, 24))
        });
    let can_merge = ready && overview.is_some_and(|o| merge_refusal(o).is_none());
    let can_pr = ready && overview.is_some_and(|o| o.ahead > 0 && o.base.is_some());
    let actions = row![
        ui::btn(look, Kind::Ghost, "Remove worktree")
            .on_press_maybe(ready.then(|| act(MergeMsg::Remove))),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Close").on_press(act(MergeMsg::Close)),
        ui::btn(look, Kind::Default, "Open pull request")
            .on_press_maybe(can_pr.then(|| act(MergeMsg::PullRequest))),
        ui::btn(look, Kind::Primary, merge_label)
            .on_press_maybe(can_merge.then(|| act(MergeMsg::Merge))),
    ]
    .spacing(ui::tokens::SP2);
    ui::dialog_card(look, WIDTH, body.push(actions))
}

/// Names the folder, the branch and what is lost, and the folder on the button.
fn remove_view<'a>(look: &Look, overview: &MergeOverview) -> Element<'a, Msg> {
    let mut lost = Vec::new();
    if overview.worktree_dirty > 0 {
        lost.push(plural(overview.worktree_dirty, "uncommitted file"));
    }
    if overview.ahead > 0 {
        let verb = if overview.ahead == 1 { "is" } else { "are" };
        lost.push(format!(
            "{} that {verb} not merged",
            plural(overview.ahead, "commit")
        ));
    }
    let loss = if lost.is_empty() {
        String::new()
    } else {
        format!(" It still has {}, which will be lost.", lost.join(" and "))
    };
    let body = format!(
        "This deletes the folder {} and the branch {}.{loss}",
        overview.path, overview.branch
    );
    ui::dialog_frame(
        look,
        format!("Remove the worktree {}?", folder_name(&overview.path)),
        ui::tc(look, Role::Body, Ink::Text2, body).into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(act(MergeMsg::RemoveCancel))
                .into(),
            ui::btn(
                look,
                Kind::Danger,
                format!("Remove {}", ui::fit_text(&folder_name(&overview.path), 28)),
            )
            .on_press(act(MergeMsg::RemoveConfirm))
            .into(),
        ],
    )
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let dialog = app.merge.as_ref()?;
    let look = Look::new(p);
    let shown = match &dialog.removing {
        Some(overview) => remove_view(&look, overview),
        None => dialog_view(&look, dialog),
    };
    Some(ui::dialog_layer(&look, shown))
}
