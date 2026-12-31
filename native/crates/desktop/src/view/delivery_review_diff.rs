//! The diff of the chosen file, unified or side by side, with its threads, drafts and comment boxes under their lines.

use super::delivery_review::act;
use super::delivery_review_body::Page;
use crate::app::Msg;
use crate::delivery_detail::FileView;
use crate::delivery_review::{split_rows, DiffLine, LineKind, ReviewMsg as Rm, SplitSide, Target};
use crate::ui::{self, Ink, Role};
use dawsha_devops::model::LineAnchor;
use iced::widget::{column, container, responsive, row, Id, Space};
use iced::{Element, Length, Padding};

/// How far a card sits in from the diff's left edge, under the unified code and in the split view.
const UNIFIED_INSET: f32 = 126.0;
const SPLIT_INSET: f32 = 16.0;

/// The file's path at the end of the room beside the layout switch, cut with "…" when it does not fit.
fn path_words<'a>(look: &ui::Look, path: String) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        let shown = ui::fit_width(&path, size.width, Role::MonoSm, None);
        let words = ui::line(&look, Role::MonoSm, Ink::Text2, shown.clone());
        let words: Element<'_, Msg> = if shown == path {
            words.into()
        } else {
            ui::tip_on(&look, words, path.clone())
        };
        container(words)
            .width(Length::Fill)
            .center_y(Length::Fill)
            .into()
    })
    .height(Length::Shrink)
    .into()
}

impl<'a> Page<'a> {
    /// A file's path, and over the first one the choice of layout for them all.
    fn title_bar(&self, path: &str, first: bool) -> Element<'a, Msg> {
        let look = &self.look;
        let split = self.state.review_split;
        let layouts = first.then(|| {
            ui::flat_choices(
                look,
                ui::tokens::H_SM,
                vec![
                    ("Unified", !split, act(Rm::Split(false))),
                    ("Side by side", split, act(Rm::Split(true))),
                ],
            )
        });
        container(
            row![path_words(look, path.to_string())]
                .push(layouts)
                .height(Length::Fixed(ui::tokens::H_SM))
                .spacing(ui::tokens::SP3)
                .align_y(iced::Alignment::Center),
        )
        .padding(Padding::from([6.0, ui::tokens::SP4]))
        .into()
    }

    fn comment(
        &self,
        line: &DiffLine,
        also: Option<&DiffLine>,
        path: &str,
    ) -> Option<ui::Comment<Msg>> {
        let anchor = line.anchor(path)?;
        let other = also.and_then(|line| line.anchor(path));
        let at = |mark: &Option<LineAnchor>| {
            mark.as_ref()
                .is_some_and(|mark| *mark == anchor || Some(mark) == other.as_ref())
        };
        Some(ui::Comment {
            shown: at(&self.pane.hovered) || at(&self.pane.cursor),
            press: act(Rm::Compose(Target::Line(anchor.clone()))),
            enter: act(Rm::Hover(anchor.clone())),
            exit: act(Rm::Unhover(anchor)),
        })
    }

    fn code(&self, line: &'a DiffLine, changed: Option<(usize, usize)>) -> ui::Code<'a> {
        ui::Code {
            mark: match line.kind {
                LineKind::Added => ui::DiffMark::Added,
                LineKind::Removed => ui::DiffMark::Removed,
                LineKind::Same => ui::DiffMark::Same,
            },
            text: &line.text,
            spans: if self.look.p.bg.r > 0.5 {
                &line.light
            } else {
                &line.dark
            },
            changed,
        }
    }

    /// The threads, drafts and comment box that belong under a line.
    fn under(&self, path: &str, line: &DiffLine) -> Vec<Element<'a, Msg>> {
        let mut out: Vec<Element<'a, Msg>> = self
            .view
            .threads
            .iter()
            .filter(|thread| {
                !thread.outdated
                    && thread
                        .anchor
                        .as_ref()
                        .is_some_and(|at| at.path == path && line.holds(at))
            })
            .map(|thread| self.thread(thread))
            .collect();
        if let Some(anchor) = line.anchor(path) {
            if self.view.unplaced(&self.pane.drafts).is_empty() {
                out.extend(self.drafted(&Target::Line(anchor), "Your draft, sent when you submit"));
            } else {
                out.extend(self.composer(&Target::Line(anchor)));
            }
        }
        if let Some(remark) = self.guide_remark(path, line) {
            out.push(remark);
        }
        out
    }

    fn guide_remark(&self, path: &str, line: &DiffLine) -> Option<Element<'a, Msg>> {
        let number = line.new?;
        let remark = super::delivery_guide::diff_scope(&self.view.files, self.guide_step?)
            .remarks
            .iter()
            .find_map(|file| {
                (file.path == path && file.start == number)
                    .then_some(file.remark.as_deref())
                    .flatten()
            })?;
        let body = column![
            ui::line(&self.look, Role::CardTitle, Ink::Text2, "Guide"),
            ui::t(&self.look, Role::Body, remark.to_string()),
        ]
        .spacing(ui::tokens::SP_H);
        Some(ui::thread_card(&self.look, false, body))
    }

    fn first_guide_line(&self, path: &str, line: &DiffLine) -> bool {
        let Some(step) = self.guide_step else {
            return false;
        };
        let Some(first) = step.files.first() else {
            return false;
        };
        first.path == path && line.new == Some(first.start)
    }

    fn guide_target(&self) -> Id {
        Id::from(format!("review-guide-step-{}", self.state.guide.step))
    }

    fn inset(cards: Vec<Element<'a, Msg>>, left: f32) -> Option<Element<'a, Msg>> {
        if cards.is_empty() {
            return None;
        }
        Some(
            container(column(cards).spacing(ui::tokens::SP2))
                .width(Length::Fill)
                .padding(Padding {
                    top: ui::tokens::SP2,
                    right: ui::tokens::SP4,
                    bottom: ui::tokens::SP2,
                    left,
                })
                .into(),
        )
    }

    fn unified(&self, file: &'a FileView, lines: &'a [DiffLine]) -> Vec<Element<'a, Msg>> {
        let mut out = Vec::new();
        for line in lines {
            let row = ui::diff_line(
                &self.look,
                self.code(line, None),
                line.old,
                line.new,
                self.comment(line, None, &file.path),
            );
            if self.first_guide_line(&file.path, line) {
                out.push(container(row).id(self.guide_target()).into());
            } else {
                out.push(row);
            }
            out.extend(Self::inset(self.under(&file.path, line), UNIFIED_INSET));
        }
        out
    }

    fn side(
        &self,
        path: &str,
        side: Option<SplitSide<'a>>,
        other: Option<SplitSide<'a>>,
        old: bool,
    ) -> ui::Half<'a, Msg> {
        let other = other.map(|side| side.line);
        let comment = side.and_then(|side| self.comment(side.line, other, path));
        let shown = side.map(|side| {
            let number = if old { side.line.old } else { side.line.new };
            (self.code(side.line, side.mark), number)
        });
        let comment = comment.filter(|_| side.is_some_and(|side| side.line.kind != LineKind::Same));
        ui::diff_side(&self.look, shown, comment)
    }

    fn split(
        &self,
        file: &'a FileView,
        hunk: &'a crate::delivery_review::Hunk,
    ) -> Vec<Element<'a, Msg>> {
        let mut out = Vec::new();
        for pair in split_rows(hunk) {
            let (left, right) = (pair.left, pair.right);
            let both = ui::diff_pair(
                &self.look,
                self.side(&file.path, left, right, true),
                self.side(&file.path, right, left, false),
            );
            if left.is_some_and(|side| self.first_guide_line(&file.path, side.line))
                || right.is_some_and(|side| self.first_guide_line(&file.path, side.line))
            {
                out.push(container(both).id(self.guide_target()).into());
            } else {
                out.push(both);
            }
            let mut cards = Vec::new();
            if let Some(left) = left.filter(|side| side.line.kind == LineKind::Removed) {
                cards.extend(self.under(&file.path, left.line));
            }
            if let Some(right) = right {
                cards.extend(self.under(&file.path, right.line));
            }
            out.extend(Self::inset(cards, SPLIT_INSET));
        }
        out
    }

    pub(super) fn diff(&self) -> Element<'a, Msg> {
        let look = &self.look;
        let view: &'a crate::delivery_detail::DetailView = self.view;
        let files: Vec<&'a FileView> = match self.guide_step {
            Some(step) => super::delivery_guide::diff_scope(&view.files, step).files,
            None => view
                .files
                .iter()
                .find(|file| file.path == self.pane.selected)
                .into_iter()
                .collect(),
        };
        if files.is_empty() {
            let words = if self.guide_step.is_some() {
                "No guide files match this pull request."
            } else {
                "Pick a file to see its changes"
            };
            return container(ui::line(look, Role::Body, Ink::Text3, words))
                .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP4]))
                .into();
        }
        let mut out = column![];
        for (index, file) in files.into_iter().enumerate() {
            out = out.push(self.file_diff(file, index == 0));
        }
        out.push(Space::new().height(Length::Fixed(ui::tokens::SP6)))
            .into()
    }

    fn file_diff(&self, file: &'a FileView, first: bool) -> Element<'a, Msg> {
        let look = &self.look;
        let note = |words: &'static str| {
            container(ui::line(look, Role::Body, Ink::Text3, words))
                .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP4]))
        };
        let mut out = column![self.title_bar(&file.path, first), ui::seam(look)];
        if file.too_large {
            out = out.push(note(
                "This file is too big to show here. Open it in the browser to see it.",
            ));
        } else if file.hunks.is_empty() {
            out = out.push(note(
                "There's no text diff for this file, so it is probably binary or only renamed.",
            ));
        }
        for hunk in &file.hunks {
            out = out.push(
                container(ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    hunk.title.clone(),
                ))
                .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP4])),
            );
            let rows = if self.state.review_split {
                self.split(file, hunk)
            } else {
                self.unified(file, &hunk.lines)
            };
            out = out.push(column(rows));
        }
        out.into()
    }
}
