//! The questions before something is stopped or removed, the start dialog and the review of the collecting branch.

use super::{cut_text, send};
use crate::app::{App, Msg};
use crate::orch::screen::{Review, ReviewFile};
use crate::orch::words::{self, GOAL_SHOWN, NAME_SHOWN};
use crate::orch::{Confirm, OrchUiMsg};
use crate::theme::Palette;
use crate::ui::tokens::{SP2, SP3};
use crate::ui::{self, Ink, Kind, Look, Role, Tone, Verb};
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

const REVIEW_WIDTH: f32 = 760.0;
/// Files and lines of each drawn in the review.
const REVIEW_FILES: usize = 40;
const REVIEW_LINES: usize = 120;

pub(in crate::view) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let mut layers = Vec::new();
    if app.orch.setup.is_some() {
        layers.extend(super::setup::layer(app, &look));
    }
    if let Some(review) = &app.orch.review {
        layers.push(ui::dialog_layer(&look, review_card(app, &look, review)));
    }
    if let Some(ask) = app
        .orch
        .confirm
        .as_ref()
        .and_then(|c| question(app, &look, c))
    {
        layers.push(ui::dialog_layer(&look, ask));
    }
    layers.extend(super::factory::layers(app, &look));
    layers
}

/// The confirmation, which names the item in its message and on its button.
fn question<'a>(app: &App, look: &Look, confirm: &Confirm) -> Option<Element<'a, Msg>> {
    let yes = send(OrchUiMsg::Confirmed);
    let no = send(OrchUiMsg::Cancel);
    Some(match confirm {
        Confirm::StopTask { run, task } => {
            let task = app.orch_run(run)?.task(task)?;
            let place = task
                .branch
                .as_ref()
                .map_or("its worktree".to_owned(), |b| format!("the worktree {b}"));
            ui::confirm(
                look,
                Verb::Stop,
                "task",
                &words::cut(&task.title, GOAL_SHOWN),
                &format!("stops now. Its changes stay in {place}, and the other tasks carry on."),
                yes,
                no,
            )
        }
        Confirm::End { run } => {
            let run = app.orch_run(run)?;
            ui::confirm(
                look,
                Verb::Stop,
                "run",
                &words::cut(&run.goal, NAME_SHOWN),
                "ends here. No new task starts. The branches and worktrees stay.",
                yes,
                no,
            )
        }
        Confirm::RemoveRule { text, .. } => ui::confirm(
            look,
            Verb::Remove,
            "project rule",
            &words::cut(text, GOAL_SHOWN),
            "is no longer followed in this project.",
            yes,
            no,
        ),
        Confirm::PullRequest { run } => {
            let run = app.orch_run(run)?;
            let files: std::collections::HashSet<&String> =
                run.tasks.iter().flat_map(|task| &task.changed).collect();
            let with = match files.len() {
                0 => String::new(),
                1 => " with 1 file".to_owned(),
                count => format!(" with {count} files"),
            };
            let words = format!(
                "It pushes the branch {}{with}. Nothing is merged.",
                run.branch
            );
            let buttons = vec![
                ui::btn(look, Kind::Default, "Cancel").on_press(no).into(),
                ui::btn(look, Kind::Primary, "Open the pull request")
                    .on_press(yes)
                    .into(),
            ];
            ui::dialog_frame(
                look,
                format!(
                    "Open a pull request for “{}”?",
                    words::cut(&run.goal, NAME_SHOWN)
                ),
                ui::tc(look, Role::Body, Ink::Text2, words).into(),
                buttons,
            )
        }
        Confirm::Dismiss { run } => {
            let run = app.orch_run(run)?;
            ui::confirm(
                look,
                Verb::Remove,
                "run",
                &words::cut(&run.goal, NAME_SHOWN),
                "leaves the list, and its merge folder is removed. The task branches and worktrees stay.",
                yes,
                no,
            )
        }
    })
}

fn review_card<'a>(app: &App, look: &Look, review: &'a Review) -> Element<'a, Msg> {
    let branch = app
        .orch_run(&review.run)
        .map_or_else(String::new, |run| run.branch.clone());
    let body: Element<'a, Msg> = match &review.result {
        None => ui::loading(look, "Reading the changes…"),
        Some(Err(why)) => ui::callout(look, ui::Severity::Error, why.clone(), None),
        Some(Ok(files)) if files.is_empty() => {
            ui::empty_line(look, "The branch has no changes yet.")
        }
        Some(Ok(files)) => {
            let mut list = Column::new().spacing(SP3);
            for file in files.iter().take(REVIEW_FILES) {
                list = list.push(file_block(look, file));
            }
            container(ui::scroll_fit(
                look,
                list,
                (app.window.height - 220.0).max(160.0),
            ))
            .into()
        }
    };
    let close = ui::btn(look, Kind::Default, "Close").on_press(send(OrchUiMsg::ReviewClose));
    let card = column![
        ui::tc(look, Role::DialogTitle, Ink::Text, "Changes of the run"),
        cut_text(look, Role::MonoSm, Ink::Text3, &branch, NAME_SHOWN * 2),
        body,
        row![Space::new().width(Length::Fill), close].spacing(SP2),
    ]
    .spacing(SP3);
    ui::dialog_card(look, REVIEW_WIDTH.min(app.window.width - 48.0), card)
}

fn file_block<'a>(look: &Look, file: &'a ReviewFile) -> Element<'a, Msg> {
    let top = row![
        cut_text(look, Role::Mono, Ink::Text, &file.path, NAME_SHOWN * 2),
        ui::chip::<Msg>(look, Tone::Neutral, file.status.clone()).size(ui::ChipSize::Sm),
    ]
    .spacing(SP2);
    let mut lines = Column::new();
    for line in file
        .patch
        .lines()
        .skip_while(|l| !l.starts_with("@@"))
        .take(REVIEW_LINES)
    {
        let ink = match line.chars().next() {
            Some('+') => Ink::Accent,
            Some('-') => Ink::Danger,
            Some('@') => Ink::Text3,
            _ => Ink::Text2,
        };
        lines = lines.push(ui::tc(look, Role::MonoSm, ink, words::cut_end(line, 110)));
    }
    column![
        top,
        ui::tile(look, ui::Tile::Well, lines).width(Length::Fill)
    ]
    .spacing(SP2)
    .into()
}
