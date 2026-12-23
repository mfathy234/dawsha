//! The review parts of Source control: the scope row, every checkout's changes, the comments and what
//! sends them, and what a comment or an agent adds to a line of the diff.

use super::{counts_of, letter_ink, scm};
use crate::app::files::review::{added_lines, live_sessions};
use crate::app::{App, Msg};
use crate::files_ui::{ReviewGroup, ScmDiff, ScmState, ScmUi};
use crate::review_drafts::{self, DraftStatus, ReviewDraft};
use crate::ui::diff::{DiffMark, Extras, LineExtras};
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length};
use std::collections::BTreeMap;
use std::rc::Rc;

/// The comments list scrolls from this height.
const COMMENTS_HEIGHT: f32 = 120.0;
const COMMENT_ROW: f32 = 56.0;

pub(super) fn scope<'a>(look: &Look, state: &ScmState) -> Element<'a, Msg> {
    let all = state.panel.all;
    ui::segmented(
        look,
        ui::SegStyle::Quiet,
        true,
        vec![
            ui::segment("This checkout", !all, scm(ScmUi::Scope(false))),
            ui::segment("All sessions", all, scm(ScmUi::Scope(true))),
        ],
    )
}

pub(super) fn all<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let words = |words: &'static str| {
        container(ui::tc(look, Role::Secondary, Ink::Text3, words))
            .padding(ui::tokens::SP2)
            .height(Length::Fill)
            .into()
    };
    let Some(groups) = &app.files.scm.panel.groups else {
        return words("Reading every checkout\u{2026}");
    };
    if groups.is_empty() {
        return words("Nothing to review. No session has changed any files yet.");
    }
    let mut list = column![].spacing(ui::tokens::SP3);
    for group in groups {
        list = list.push(checkout(app, look, group));
    }
    container(ui::scroll(look, list))
        .padding(iced::Padding::ZERO.top(ui::tokens::SP2))
        .height(Length::Fill)
        .into()
}

fn checkout<'a>(app: &App, look: &Look, group: &ReviewGroup) -> Element<'a, Msg> {
    let added: u64 = group.files.iter().filter_map(|file| file.added).sum();
    let removed: u64 = group.files.iter().filter_map(|file| file.removed).sum();
    let count = group.files.len();
    let mut who = row![].spacing(ui::tokens::SP2).align_y(Alignment::Center);
    if let Some(session) = group.sessions.first() {
        who = who.push(super::super::home_marks::agent_mark(
            look,
            session.kind,
            app.settings.theme,
        ));
    }
    who = who
        .push(
            container(ui::fit_line(
                look,
                Role::Label,
                Ink::Text,
                group.heading().to_string(),
            ))
            .width(Length::Fill)
            .clip(true),
        )
        .push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            format!("{count} file{}", if count == 1 { "" } else { "s" }),
        ))
        .push(counts_of(look, added, removed));
    let mut head = column![container(who).padding([0.0, ui::tokens::SP2])].spacing(2);
    let link = |label: String, session| {
        ui::list_row(look, label)
            .light()
            .compact()
            .on_press(scm(ScmUi::Jump(session)))
    };
    if group.main {
        for session in &group.sessions {
            head = head.push(link(session.title.clone(), session.session));
        }
    } else if let Some(session) = group.sessions.first() {
        head = head.push(link("Go to session".to_string(), session.session));
    }
    if !group.main && !group.branch.is_empty() && group.branch != group.heading() {
        head = head.push(
            container(ui::fit_line(
                look,
                Role::Caption,
                Ink::Text3,
                group.branch.clone(),
            ))
            .padding([0.0, ui::tokens::SP2]),
        );
    }
    let mut body = column![head].spacing(2);
    for file in &group.files {
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        let mut trailing = row![].spacing(ui::tokens::SP2).align_y(Alignment::Center);
        if file.added.is_some() || file.removed.is_some() {
            trailing = trailing.push(counts_of(
                look,
                file.added.unwrap_or(0),
                file.removed.unwrap_or(0),
            ));
        }
        trailing = trailing.push(
            container(ui::tc(
                look,
                Role::MonoSm,
                letter_ink(file.letter),
                file.letter.to_string(),
            ))
            .center_x(Length::Fixed(14.0)),
        );
        body = body.push(ui::file_row(
            look,
            ui::FileRow {
                lead: ui::file_mark(look, &file.path),
                name: name.to_string(),
                folder: folder.to_string(),
                trailing: Some(trailing.into()),
                selected: false,
                on_press: scm(ScmUi::OpenAcross(group.folder.clone(), file.path.clone())),
                on_right_press: None,
            },
        ));
    }
    body.into()
}

/// The comments of the checkout shown.
fn drafts(app: &App) -> impl Iterator<Item = &ReviewDraft> {
    let folder = app.files.folder.as_deref();
    app.settings.review_drafts.iter().filter(move |draft| {
        draft.status != DraftStatus::Dismissed
            && crate::files_ui::same_folder(Some(&draft.folder), folder)
    })
}

/// Every comment on this checkout's diff, with jump to, edit and delete; sent ones stay as history.
pub(super) fn comments<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let rows: Vec<&ReviewDraft> = drafts(app).collect();
    if rows.is_empty() {
        return None;
    }
    let folded = app.files.scm.panel.comments_folded;
    let waiting = rows
        .iter()
        .filter(|draft| draft.status == DraftStatus::Open)
        .count();
    let sent = rows.len() - waiting;
    let chevron = if folded {
        ui::icons::CHEVRON_RIGHT
    } else {
        ui::icons::CHEVRON_DOWN
    };
    let mut head = ui::list_row(look, format!("Comments ({waiting})"))
        .lead(ui::Lead::Element(ui::icon_ink(
            look,
            chevron,
            14.0,
            Ink::Text3,
        )))
        .compact()
        .on_press(scm(ScmUi::CommentsFold));
    if sent > 0 {
        head = head.trailing(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            format!("{sent} sent"),
        ));
    }
    let mut body = column![ui::seam(look), head].spacing(ui::tokens::SP1);
    if !folded {
        let shown = app
            .files
            .scm
            .diff
            .as_ref()
            .zip(app.files.scm.selected.as_deref());
        let lines: Vec<&str> =
            shown.map_or_else(Vec::new, |(diff, _)| diff.current.lines().collect());
        let mut list = column![].spacing(2);
        for draft in &rows {
            let outdated = shown.is_some_and(|(_, path)| path == draft.path)
                && review_drafts::anchor(draft, &lines).is_none();
            list = list.push(comment_row(look, draft, outdated));
        }
        body = body.push(if rows.len() as f32 * COMMENT_ROW > COMMENTS_HEIGHT {
            Element::from(container(ui::scroll(look, list)).height(Length::Fixed(COMMENTS_HEIGHT)))
        } else {
            list.into()
        });
    }
    Some(body.into())
}

fn comment_row<'a>(look: &Look, draft: &ReviewDraft, outdated: bool) -> Element<'a, Msg> {
    let sent = draft.status == DraftStatus::Sent;
    let words = draft.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let jump = ui::list_row(look, words)
        .plain(if sent { Ink::Text2 } else { Ink::Text })
        .compact()
        .on_press(scm(ScmUi::CommentJump(draft.id.clone())));
    let mut head = row![container(
        ui::tc(look, Role::MonoSm, Ink::Text3, short_place(&draft.place()))
            .wrapping(iced::widget::text::Wrapping::None)
    )
    .width(Length::Fill)
    .padding([0.0, ui::tokens::SP2])
    .clip(true)]
    .spacing(2)
    .align_y(Alignment::Center);
    if outdated || sent {
        head = head.push(
            container(ui::tc(
                look,
                Role::Caption,
                Ink::Text3,
                if outdated { "Outdated" } else { "Sent" },
            ))
            .padding(iced::Padding::ZERO.right(ui::tokens::SP2)),
        );
    }
    if !sent {
        head = head
            .push(small(look, "Edit", ScmUi::CommentEdit(draft.id.clone())))
            .push(small(
                look,
                "Delete",
                ScmUi::CommentDelete(draft.id.clone()),
            ));
    }
    column![head, jump].into()
}

/// The place cut in the middle, so that the line number stays in view.
fn short_place(place: &str) -> String {
    let chars: Vec<char> = place.chars().collect();
    if chars.len() <= 14 {
        return place.to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 8..].iter().collect();
    format!("{head}\u{2026}{tail}")
}

fn small<'a>(look: &Look, label: &'static str, message: ScmUi) -> Element<'a, Msg> {
    ui::btn(look, Kind::Ghost, label)
        .size(ui::Size::Xs)
        .on_press(scm(message))
        .into()
}

pub(super) fn note_toggle<'a>(look: &Look) -> Element<'a, Msg> {
    ui::btn(look, Kind::Ghost, "Note to agent")
        .size(ui::Size::Sm)
        .on_press(scm(ScmUi::NoteToggle))
        .into()
}

/// The note field and the button that sends the comments, when there is something to send or say.
pub(super) fn send_note<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let panel = &app.files.scm.panel;
    let folder = app.files.folder.as_deref()?;
    let count = review_drafts::sendable(&app.settings.review_drafts, folder).len();
    let note = panel.note.trim();
    let open = panel.note_open || !note.is_empty();
    if !open && count == 0 {
        return None;
    }
    let live = live_sessions(app);
    let to = match live.as_slice() {
        [only] => only.kind.agent().unwrap_or("agent"),
        _ => "agent",
    };
    let label = match count {
        0 => format!("Send note to {to}"),
        1 => format!("Send 1 comment to {to}"),
        count => format!("Send {count} comments to {to}"),
    };
    let mut body = column![].spacing(ui::tokens::SP2);
    if open {
        body = body.push(
            ui::field(look, "Overall note for the agent", panel.note.clone())
                .on_input(|note| scm(ScmUi::Note(note)))
                .on_submit(scm(ScmUi::Send(None))),
        );
    }
    body = body.push(
        ui::btn(look, Kind::Primary, label)
            .size(ui::Size::Sm)
            .on_press_maybe((count > 0 || !note.is_empty()).then(|| scm(ScmUi::Send(None)))),
    );
    Some(body.into())
}

/// A comment under its line: its words with Edit and Delete, or the field it is typed in.
fn comment_box(look: &Look, draft: &ReviewDraft, editing: bool) -> Element<'static, Msg> {
    let look = *look;
    let body: Element<'static, Msg> = if editing {
        column![
            ui::field(
                &look,
                format!("Comment on line {}", draft.line),
                draft.text.clone()
            )
            .on_input(|text| scm(ScmUi::CommentText(text)))
            .on_submit(scm(ScmUi::CommentSave)),
            row![
                small(&look, "Save comment", ScmUi::CommentSave),
                small(&look, "Cancel", ScmUi::CommentCancel),
            ]
            .spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP2)
        .into()
    } else {
        // The words start where the labels of the buttons under them do.
        let inset = |content: Element<'static, Msg>| {
            container(content).padding(iced::Padding::ZERO.left(ui::tokens::SP2))
        };
        let words = inset(
            ui::t(&look, Role::Body, draft.text.clone())
                .width(Length::Fill)
                .into(),
        );
        if draft.status == DraftStatus::Sent {
            column![
                words,
                inset(ui::tc(&look, Role::Caption, Ink::Text3, "Sent").into())
            ]
            .spacing(ui::tokens::SP1)
            .into()
        } else {
            column![
                words,
                row![
                    small(&look, "Edit", ScmUi::CommentEdit(draft.id.clone())),
                    small(&look, "Delete", ScmUi::CommentDelete(draft.id.clone())),
                ]
                .spacing(ui::tokens::SP2),
            ]
            .spacing(ui::tokens::SP2)
            .into()
        }
    };
    let left = if editing {
        ui::tokens::SP3
    } else {
        ui::tokens::SP1
    };
    let fill = look.p.raised;
    container(
        container(body)
            .padding(iced::Padding {
                top: ui::tokens::SP2,
                right: ui::tokens::SP3,
                bottom: ui::tokens::SP2,
                left,
            })
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(fill)),
                border: iced::Border {
                    radius: ui::tokens::R_CARD.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            }),
    )
    .padding(iced::Padding {
        top: 4.0,
        bottom: 6.0,
        ..iced::Padding::ZERO
    })
    .into()
}

/// What the chosen file's lines carry: who wrote them, the + for a comment and the comments themselves.
pub(super) fn extras(app: &App, path: &str, diff: &ScmDiff, look: &Look) -> Extras<Msg> {
    let lines: Vec<&str> = diff.current.lines().collect();
    let added = added_lines(&diff.base, &diff.current);
    let editing = app.files.scm.panel.editing.as_ref();
    let mut placed: BTreeMap<usize, Vec<(ReviewDraft, bool)>> = BTreeMap::new();
    let saved = drafts(app).filter(|draft| draft.path == path);
    let fresh = editing.filter(|draft| {
        draft.path == path
            && !app
                .settings
                .review_drafts
                .iter()
                .any(|old| old.id == draft.id)
    });
    for draft in saved.chain(fresh) {
        let open = editing.filter(|open| open.id == draft.id);
        let draft = open.unwrap_or(draft);
        if let Some(line) = review_drafts::anchor(draft, &lines) {
            placed
                .entry(draft.end_line.map_or(line, |end| line + end - draft.line))
                .or_default()
                .push((draft.clone(), open.is_some()));
        }
    }
    let blame = app
        .files
        .scm
        .panel
        .blame
        .as_ref()
        .filter(|(of, _)| of == path)
        .map(|(_, sources)| {
            let added: Vec<u32> = added
                .iter()
                .filter_map(|line| u32::try_from(*line).ok())
                .collect();
            dawsha_status::activity::blame_lines(&added, sources)
        })
        .unwrap_or_default();
    let look = *look;
    let theme = app.settings.theme;
    let path = path.to_string();
    Some(Rc::new(move |line, mark: DiffMark| {
        let is_added = mark == DiffMark::Added;
        let under = placed.get(&line).map(|found| {
            let mut list = column![];
            for (draft, open) in found {
                list = list.push(comment_box(&look, draft, *open));
            }
            list.into()
        });
        let who = u32::try_from(line)
            .ok()
            .and_then(|line| blame.get(&line))
            .filter(|_| is_added)
            .map(|blame| blame_mark(&look, blame, theme));
        LineExtras {
            add: is_added.then(|| scm(ScmUi::CommentAdd(path.clone(), line))),
            mark: who,
            under,
        }
    }))
}

fn blame_mark(
    look: &Look,
    blame: &dawsha_status::activity::LineBlame,
    theme: crate::settings::Theme,
) -> Element<'static, Msg> {
    let letter: Element<'static, Msg> = match blame.agent.as_deref() {
        Some(agent) => {
            let (letter, _, _) = crate::theme::mark(crate::pane::kind_of(agent), theme);
            ui::tc(look, Role::Caption, Ink::Text3, letter).into()
        }
        None => Space::new().into(),
    };
    let words = if blame.task.is_empty() {
        blame.label.clone()
    } else {
        format!("{}: {}", blame.label, blame.task)
    };
    ui::tip_on(look, letter, words)
}
