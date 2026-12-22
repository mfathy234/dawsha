//! The review page's main column: the conversation, then the diff with its threads, drafts and comment boxes in place.

use super::delivery_review::{act, one_line};
use crate::app::Msg;
use crate::delivery_detail::{DetailPane, DetailView, ThreadBlock};
use crate::delivery_review::{actionable, Draft, LineKind, ReviewMsg as Rm, Target};
use crate::delivery_ui::DeliveryState;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::model::PipelineStatus;
use iced::widget::{column, row};
use iced::{Element, Length};

pub(super) struct Page<'a> {
    pub(super) pane: &'a DetailPane,
    pub(super) view: &'a DetailView,
    pub(super) state: &'a DeliveryState,
    pub(super) look: Look,
}

impl<'a> Page<'a> {
    /// The open comment box when it is for `target`.
    fn composer(&self, target: &Target) -> Option<Element<'a, Msg>> {
        let draft = self.pane.composer.as_ref()?;
        if draft.target != *target {
            return None;
        }
        let save = match target {
            Target::Reply(_) => "Add reply to review",
            _ => "Add to review",
        };
        Some(
            column![
                ui::code_editor(
                    &self.look,
                    &self.state.review_editor,
                    |action| act(Rm::Edit(action)),
                    90.0
                ),
                row![
                    ui::btn(&self.look, Kind::Primary, save).on_press(act(Rm::SaveDraft)),
                    ui::btn(&self.look, Kind::Default, "Cancel").on_press(act(Rm::CancelDraft)),
                ]
                .spacing(ui::tokens::SP2),
            ]
            .spacing(ui::tokens::SP2)
            .into(),
        )
    }

    fn draft(&self, draft: &Draft, place: &str, editable: bool) -> Element<'a, Msg> {
        let mut actions =
            row![ui::t(&self.look, Role::Caption, place.to_string()).width(Length::Fill)]
                .spacing(ui::tokens::SP2)
                .align_y(iced::Alignment::Center);
        if editable {
            actions = actions.push(
                ui::btn(&self.look, Kind::Ghost, "Edit")
                    .size(ui::Size::Sm)
                    .on_press(act(Rm::Compose(draft.target.clone()))),
            );
        }
        actions = actions.push(
            ui::btn(&self.look, Kind::Ghost, "Discard draft")
                .size(ui::Size::Sm)
                .on_press(act(Rm::Discard(draft.target.clone()))),
        );
        ui::tile(
            &self.look,
            ui::Tile::Well,
            column![actions, ui::t(&self.look, Role::Body, draft.text.clone())]
                .spacing(ui::tokens::SP1),
        )
        .width(Length::Fill)
        .into()
    }

    /// The saved drafts for `target`, or the box editing them.
    fn drafted(&self, target: &Target, place: &str) -> Vec<Element<'a, Msg>> {
        if let Some(composer) = self.composer(target) {
            return vec![composer];
        }
        self.pane
            .drafts
            .iter()
            .filter(|draft| draft.target == *target)
            .map(|draft| self.draft(draft, place, true))
            .collect()
    }

    fn thread(&self, thread: &ThreadBlock) -> Element<'a, Msg> {
        let look = &self.look;
        let open = !self.pane.collapsed.contains(&thread.id);
        let resolved = if thread.resolved { " · resolved" } else { "" };
        let chevron = if open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        };
        let mut body = column![row![
            ui::icon_btn(
                look,
                chevron,
                if open {
                    "Hide comments"
                } else {
                    "Show comments"
                },
                ui::IconSize::Sm,
                false,
                Some(act(Rm::ToggleThread(thread.id.clone()))),
            ),
            one_line(
                look,
                Role::Secondary,
                Ink::Text2,
                match &thread.anchor {
                    Some(anchor) if self.placed(thread) =>
                        format!("On line {}{resolved}", anchor.line),
                    _ => format!("{}{resolved}", thread.heading),
                }
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center)]
        .spacing(ui::tokens::SP2);
        if open {
            for comment in &thread.comments {
                body = body.push(
                    column![
                        row![
                            ui::avatar(look, &comment.author),
                            ui::t(look, Role::Label, comment.author.clone()),
                            ui::t(look, Role::Caption, comment.date.clone()),
                        ]
                        .spacing(ui::tokens::SP2),
                        ui::t(look, Role::Body, comment.text.clone()),
                    ]
                    .spacing(ui::tokens::SP1),
                );
            }
            body = self.thread_actions(thread, body);
        }
        ui::tile(look, ui::Tile::Well, body)
            .width(Length::Fill)
            .into()
    }

    fn thread_actions(
        &self,
        thread: &ThreadBlock,
        mut body: iced::widget::Column<'a, Msg>,
    ) -> iced::widget::Column<'a, Msg> {
        if !actionable(self.pane.provider, &thread.id) {
            return body;
        }
        let look = &self.look;
        let target = Target::Reply(thread.id.clone());
        let mut actions = row![ui::btn(look, Kind::Ghost, "Reply")
            .size(ui::Size::Sm)
            .on_press(act(Rm::Compose(target.clone())))]
        .spacing(ui::tokens::SP2);
        if !thread.resolved {
            actions = actions.push(
                ui::btn(look, Kind::Ghost, "Resolve")
                    .size(ui::Size::Sm)
                    .on_press_maybe(
                        (!self.pane.action_busy).then(|| act(Rm::AskResolve(thread.id.clone()))),
                    ),
            );
        }
        actions = actions.push(
            ui::btn(look, Kind::Ghost, "Ask an agent to fix this")
                .size(ui::Size::Sm)
                .on_press(act(Rm::FixThread(thread.id.clone()))),
        );
        for item in self.drafted(&target, "Your reply") {
            body = body.push(item);
        }
        body.push(actions)
    }

    /// Whether a thread sits on a line of the diff as it is now.
    fn placed(&self, thread: &ThreadBlock) -> bool {
        let Some(anchor) = thread.anchor.as_ref().filter(|_| !thread.outdated) else {
            return false;
        };
        self.view.files.iter().any(|file| {
            file.path == anchor.path
                && file
                    .hunks
                    .iter()
                    .flat_map(|hunk| &hunk.lines)
                    .any(|line| line.holds(anchor))
        })
    }

    pub(super) fn conversation(&self) -> Vec<Element<'a, Msg>> {
        let look = &self.look;
        let mut out = vec![ui::group_header(look, "Conversation", vec![])];
        for (id, name, rerunnable) in &self.view.pipelines {
            if *rerunnable && self.view.pipeline_status == PipelineStatus::Failed {
                out.push(
                    row![
                        one_line(look, Role::Body, Ink::Text, format!("{name} failed")),
                        ui::btn(look, Kind::Ghost, "Run it again")
                            .size(ui::Size::Sm)
                            .on_press_maybe(
                                (!self.pane.action_busy).then(|| act(Rm::AskRerun(id.clone()))),
                            ),
                    ]
                    .spacing(ui::tokens::SP2)
                    .align_y(iced::Alignment::Center)
                    .into(),
                );
            }
        }
        let loose: Vec<&ThreadBlock> = self
            .view
            .threads
            .iter()
            .filter(|thread| !self.placed(thread))
            .collect();
        out.extend(loose.iter().map(|thread| self.thread(thread)));
        for draft in self.view.unplaced(&self.pane.drafts) {
            out.push(self.draft(draft, "Draft on a line that changed", false));
        }
        out.extend(self.drafted(&Target::Overall, "Your draft, sent when you submit"));
        if out.len() == 1 {
            out.push(ui::empty_line(look, "No comments yet."));
        }
        out
    }

    pub(super) fn diff(&self) -> Vec<Element<'a, Msg>> {
        let look = &self.look;
        let Some(file) = self
            .view
            .files
            .iter()
            .find(|file| file.path == self.pane.selected)
        else {
            return vec![ui::empty_line(look, "No files changed.")];
        };
        let mut out = vec![ui::t(look, Role::Mono, file.path.clone()).into()];
        if file.too_large {
            out.push(ui::empty_line(
                look,
                "This file is too large to show here. Open it in the browser.",
            ));
        } else if file.hunks.is_empty() {
            out.push(ui::empty_line(
                look,
                "There is no text to show for this file.",
            ));
        }
        for hunk in &file.hunks {
            out.push(ui::t(look, Role::Caption, hunk.title.clone()).into());
            for line in &hunk.lines {
                let anchor = line.anchor(&file.path);
                let comment = anchor
                    .clone()
                    .map(|anchor| act(Rm::Compose(Target::Line(anchor))));
                let mark = match line.kind {
                    LineKind::Added => ui::DiffMark::Added,
                    LineKind::Removed => ui::DiffMark::Removed,
                    LineKind::Same => ui::DiffMark::Same,
                };
                out.push(ui::diff_line(
                    look, mark, line.old, line.new, &line.text, comment,
                ));
                out.extend(
                    self.view
                        .threads
                        .iter()
                        .filter(|thread| {
                            !thread.outdated
                                && thread
                                    .anchor
                                    .as_ref()
                                    .is_some_and(|at| at.path == file.path && line.holds(at))
                        })
                        .map(|thread| self.thread(thread)),
                );
                if let Some(anchor) = anchor {
                    if self.view.unplaced(&self.pane.drafts).is_empty() {
                        out.extend(
                            self.drafted(&Target::Line(anchor), "Your draft, sent when you submit"),
                        );
                    } else {
                        out.extend(self.composer(&Target::Line(anchor)));
                    }
                }
            }
        }
        out
    }
}
