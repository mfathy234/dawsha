//! The conversation of the review page, and the threads, drafts and comment boxes the diff also shows.

use super::delivery_review::act;
use crate::app::Msg;
use crate::delivery_detail::{DetailPane, DetailView, ThreadBlock};
use crate::delivery_guide::GuideStep;
use crate::delivery_review::{actionable, thread_id, Draft, ReviewMsg as Rm, Target};
use crate::delivery_ui::DeliveryState;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::model::PipelineStatus;
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};

pub(super) struct Page<'a> {
    pub(super) pane: &'a DetailPane,
    pub(super) view: &'a DetailView,
    pub(super) state: &'a DeliveryState,
    pub(super) look: Look,
    pub(super) guide_step: Option<&'a GuideStep>,
}

impl<'a> Page<'a> {
    /// The open comment box when it is for `target`.
    pub(super) fn composer(&self, target: &Target) -> Option<Element<'a, Msg>> {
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

    pub(super) fn draft(&self, draft: &Draft, place: &str, editable: bool) -> Element<'a, Msg> {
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
        ui::draft_box(
            &self.look,
            column![actions, ui::t(&self.look, Role::Body, draft.text.clone())]
                .spacing(ui::tokens::SP1),
        )
    }

    /// The saved drafts for `target`, or the box editing them.
    pub(super) fn drafted(&self, target: &Target, place: &str) -> Vec<Element<'a, Msg>> {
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

    pub(super) fn thread(&self, thread: &ThreadBlock) -> Element<'a, Msg> {
        let look = &self.look;
        let open = !self.pane.collapsed.contains(&thread.id);
        let place = match &thread.anchor {
            Some(anchor) if self.placed(thread) => format!("On line {}", anchor.line),
            _ => thread.heading.clone(),
        };
        let resolved = if thread.resolved { " · resolved" } else { "" };
        let toggle = ui::icon_btn(
            look,
            if open {
                ui::icons::CHEVRON_DOWN
            } else {
                ui::icons::CHEVRON_RIGHT
            },
            if open {
                "Hide comments"
            } else {
                "Show comments"
            },
            ui::IconSize::Sm,
            false,
            Some(act(Rm::ToggleThread(thread.id.clone()))),
        );
        let title = match thread.comments.first().filter(|_| !open) {
            Some(first) => {
                let replies = thread.comments.len() - 1;
                format!(
                    "{} {place}{resolved} · {replies} replies · {}",
                    first.author,
                    first.text.lines().next().unwrap_or_default()
                )
            }
            None => format!("{place}{resolved}"),
        };
        let heading = row![
            ui::fill_line(look, Role::Secondary, Ink::Text2, title),
            toggle
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
        // N and P stand on a thread: its heading wears the keyboard's ring.
        let reached = self.pane.thread.as_ref() == Some(&thread.id);
        let mut body = column![ui::focus_ring(
            look,
            reached,
            ui::tokens::R_CONTROL,
            heading
        )]
        .spacing(ui::tokens::SP2);
        if open {
            for comment in &thread.comments {
                body = body.push(
                    row![
                        ui::avatar(look, &comment.author),
                        column![
                            row![
                                ui::line(look, Role::CardTitle, Ink::Text, comment.author.clone()),
                                ui::line(look, Role::Secondary, Ink::Text3, when(&comment.date)),
                            ]
                            .spacing(ui::tokens::SP2)
                            .align_y(iced::Alignment::Center),
                            ui::t(look, Role::Body, comment.text.clone()),
                        ]
                        .spacing(ui::tokens::SP_H),
                    ]
                    .spacing(ui::tokens::SP2),
                );
            }
            body = self.thread_actions(thread, body);
        }
        container(ui::thread_card(look, thread.resolved, body))
            .id(thread_id(&thread.id))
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
        body.push(actions.wrap())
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

    pub(super) fn conversation(&self) -> Element<'a, Msg> {
        let look = &self.look;
        let mut out = column![ui::line(look, Role::Secondary, Ink::Text3, "Conversation")]
            .spacing(ui::tokens::SP3);
        let mut empty = true;
        for (id, name, rerunnable) in &self.view.pipelines {
            if *rerunnable && self.view.pipeline_status == PipelineStatus::Failed {
                empty = false;
                out = out.push(
                    row![
                        ui::tc(look, Role::Body, Ink::Danger, format!("{name} failed")),
                        ui::btn(look, Kind::Ghost, "Run it again")
                            .size(ui::Size::Sm)
                            .on_press_maybe(
                                (!self.pane.action_busy).then(|| act(Rm::AskRerun(id.clone()))),
                            ),
                    ]
                    .spacing(ui::tokens::SP2)
                    .align_y(iced::Alignment::Center)
                    .wrap(),
                );
            }
        }
        for thread in self
            .view
            .threads
            .iter()
            .filter(|thread| !self.placed(thread))
        {
            empty = false;
            out = out.push(self.thread(thread));
        }
        for draft in self.view.unplaced(&self.pane.drafts) {
            empty = false;
            out = out.push(self.draft(draft, "Draft on a line that changed", false));
        }
        for item in self.drafted(&Target::Overall, "Your draft, sent when you submit") {
            empty = false;
            out = out.push(item);
        }
        if empty {
            out = out.push(ui::line(look, Role::Body, Ink::Text3, "No comments yet."));
        }
        container(out)
            .width(Length::Fill)
            .padding(Padding::from([ui::tokens::SP4, ui::tokens::SP6]))
            .into()
    }
}

/// "2 days ago" for a provider's timestamp, or the words as they came.
fn when(date: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(date)
        .map_or_else(|_| date.to_string(), |at| super::menus::ago(at.into()))
}
