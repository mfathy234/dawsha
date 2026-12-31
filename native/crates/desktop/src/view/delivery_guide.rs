//! The controls for making and following a pull request guide.

use crate::app::delivery_guide::{GuideMsg, GuideState, AGENTS};
use crate::app::{App, Msg};
use crate::delivery_detail::{DetailPane, DetailView, FileView};
use crate::delivery_guide::{GuideFile, GuideStep, Saved};
use crate::delivery_ui::DeliveryMsg;
use crate::pane::Kind as Agent;
use crate::theme::Palette;
use crate::ui::picker::{select_field, Choice};
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

/// A pull request with fewer files needs no guide.
const LEAST_FILES: usize = 3;
const PICK_WIDTH: f32 = 460.0;
const FIELD: f32 = 200.0;

fn act(message: GuideMsg) -> Msg {
    Msg::Delivery(DeliveryMsg::Guide(message))
}

pub(super) struct DiffScope<'a> {
    pub(super) files: Vec<&'a FileView>,
    pub(super) remarks: Vec<&'a GuideFile>,
}

/// The files and remarks from one guide step that exist in the current pull request.
pub(super) fn diff_scope<'a>(files: &'a [FileView], step: &'a GuideStep) -> DiffScope<'a> {
    let mut paths = std::collections::BTreeSet::new();
    let chosen: Vec<&FileView> = step
        .files
        .iter()
        .filter_map(|guide_file| {
            files
                .iter()
                .find(|file| file.path == guide_file.path)
                .filter(|_| paths.insert(guide_file.path.as_str()))
        })
        .collect();
    let remarks = step
        .files
        .iter()
        .filter(|file| file.remark.is_some() && paths.contains(file.path.as_str()))
        .collect();
    DiffScope {
        files: chosen,
        remarks,
    }
}

/// The button in the page's actions that asks for a guide, for a change worth one.
pub(super) fn write_action<'a>(
    state: &GuideState,
    pane: &DetailPane,
    look: &Look,
) -> Option<Element<'a, Msg>> {
    let large = pane
        .view
        .as_ref()
        .is_some_and(|view| view.files.len() >= LEAST_FILES);
    if !large || state.saved.is_some() || state.writing.is_some() || state.failed.is_some() {
        return None;
    }
    Some(
        ui::btn(look, Kind::Ghost, "Write a guide")
            .on_press(act(GuideMsg::OpenPick))
            .into(),
    )
}

/// The question which agent writes the guide.
pub(super) fn pick_layer(app: &App, palette: Palette) -> Option<Element<'_, Msg>> {
    let pick = app.delivery.guide.pick.as_ref()?;
    app.delivery.detail.as_ref()?;
    let look = Look::new(palette);
    let agents = AGENTS
        .into_iter()
        .filter(|kind| crate::app::start_chat::installed(app, *kind))
        .map(|kind| Choice::new(kind.label(), kind.label()))
        .collect();
    let picked = |label: String| {
        let kind = AGENTS.into_iter().find(|kind| kind.label() == label);
        act(GuideMsg::Agent(kind.unwrap_or(Agent::Claude)))
    };
    let model = |id: String| act(GuideMsg::Model((!id.is_empty()).then_some(id)));
    let field = |label: &'static str, control: Element<'static, Msg>| {
        column![ui::t(&look, Role::Secondary, label), control].spacing(ui::tokens::SP1)
    };
    let agent = select_field(&look, agents, pick.kind.label(), FIELD, picked);
    let model = select_field(
        &look,
        super::start_new::model_choices(app, pick.kind),
        pick.model.as_deref().unwrap_or_default(),
        FIELD,
        model,
    );
    let body = column![
        ui::t(&look, Role::DialogTitle, "Write a guide"),
        ui::tc(
            &look,
            Role::Body,
            Ink::Text2,
            "The agent reads the changes, puts them in an order that is easy to follow and says what to look at. It uses your limits and changes nothing.",
        ),
        row![field("Agent", agent), field("Model", model)].spacing(ui::tokens::SP3),
        row![
            Space::new().width(Length::Fill),
            ui::btn(&look, Kind::Ghost, "Cancel").on_press(act(GuideMsg::ClosePick)),
            ui::btn(&look, Kind::Primary, "Write the guide").on_press(act(GuideMsg::Write)),
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP4);
    Some(ui::dialog_layer_closing(
        &look,
        ui::dialog_card(&look, PICK_WIDTH, body),
        act(GuideMsg::ClosePick),
    ))
}

/// A writing or failed state above the file list.
fn status<'a>(state: &GuideState, look: &Look) -> Option<Element<'a, Msg>> {
    if state.writing.is_some() {
        return Some(
            row![
                ui::spinner::spinner(look),
                ui::fill_line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    "Writing the guide…".into()
                ),
                ui::btn(look, Kind::Ghost, "Cancel")
                    .size(ui::Size::Sm)
                    .on_press(act(GuideMsg::Cancel)),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
            .into(),
        );
    }
    state.failed.as_ref().map(|reason| {
        column![
            ui::tc(look, Role::Secondary, Ink::Danger, reason.clone()),
            ui::btn(look, Kind::Default, "Try again")
                .size(ui::Size::Sm)
                .on_press(act(GuideMsg::OpenPick)),
        ]
        .spacing(ui::tokens::SP2)
        .into()
    })
}

/// The files or guide column, kept at the same width.
pub(super) fn panel<'a>(
    state: &'a GuideState,
    view: &'a DetailView,
    look: &Look,
    width: f32,
    files: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let status = status(state, look);
    if state.saved.is_none() && status.is_none() {
        return files;
    }
    let tabs = state.saved.as_ref().map(|_| {
        ui::segmented(
            look,
            ui::SegStyle::Soft,
            true,
            vec![
                ui::segment("Files", !state.shown, act(GuideMsg::Show(false))),
                ui::segment("Guide", state.shown, act(GuideMsg::Show(true))),
            ],
        )
    });
    let head =
        container(column![].push(status).push(tabs).spacing(ui::tokens::SP2)).padding(Padding {
            top: ui::tokens::SP3,
            left: ui::tokens::SP3,
            right: ui::tokens::SP3,
            bottom: 0.0,
        });
    let content = match state.saved.as_ref().filter(|_| state.shown) {
        Some(saved) => guide_steps(state, saved, look, &view.head_sha),
        None => files,
    };
    column![head, content]
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .into()
}

/// One step: its number and title, how many files, its tick, and its words while it is the current one.
fn step_row<'a>(look: &Look, saved: &Saved, index: usize, current: bool) -> Element<'a, Msg> {
    let step = &saved.steps[index];
    let count = step
        .files
        .iter()
        .map(|file| &file.path)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let count = if count == 1 {
        "1 file".to_string()
    } else {
        format!("{count} files")
    };
    let mut words = column![
        ui::t(look, Role::Label, step.title.clone()),
        ui::line(look, Role::Caption, Ink::Text3, count),
    ]
    .spacing(ui::tokens::SP_H);
    if current {
        let mut told = column![].spacing(ui::tokens::SP1);
        for sentence in &step.sentences {
            told = told.push(ui::tc(look, Role::Secondary, Ink::Text2, sentence.clone()));
        }
        words = words.push(container(told).padding(Padding::ZERO.top(ui::tokens::SP1)));
    }
    let tick = saved
        .reviewed
        .contains(&index)
        .then(|| ui::icon_ink(look, ui::icons::CHECK, ui::tokens::ICON_SM, Ink::Done));
    let number = ui::line(look, Role::Label, Ink::Text3, (index + 1).to_string())
        .width(Length::Fixed(ui::tokens::SP4));
    let face = row![number, words.width(Length::Fill)]
        .push(tick)
        .spacing(ui::tokens::SP1);
    ui::press_row_calm(look, face, current, act(GuideMsg::Step(index)))
}

fn guide_steps<'a>(
    state: &GuideState,
    saved: &Saved,
    look: &Look,
    head_sha: &str,
) -> Element<'a, Msg> {
    let last = saved.steps.len().saturating_sub(1);
    let current = state.step.min(last);
    let byline = format!("Written by {}. It can be wrong.", saved.by);
    let mut top = column![ui::tc(look, Role::Caption, Ink::Text3, byline)].spacing(ui::tokens::SP2);
    if state.stale(head_sha) && state.writing.is_none() {
        let words = "The pull request changed since this was written.";
        top = top
            .push(ui::tc(look, Role::Secondary, Ink::Needs, words))
            .push(
                ui::btn(look, Kind::Default, "Write it again")
                    .size(ui::Size::Sm)
                    .on_press(act(GuideMsg::OpenPick)),
            );
    }
    let mut list = column![].spacing(ui::tokens::SP_H);
    for index in 0..saved.steps.len() {
        list = list.push(step_row(look, saved, index, index == current));
    }
    let lit = ui::slide::Mark::Row {
        fill: look.press,
        inset: 0.0,
        radius: ui::tokens::R_TILE,
    };
    let list = ui::slide::glide(list, Some(current), current, lit);
    let next = if current == last {
        "Reviewed"
    } else {
        "Reviewed, next"
    };
    let done = current == last && saved.reviewed.contains(&current);
    let footer = row![
        ui::btn(look, Kind::Ghost, "Back")
            .size(ui::Size::Sm)
            .on_press_maybe((current > 0).then_some(act(GuideMsg::Back))),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Primary, next)
            .size(ui::Size::Sm)
            .on_press_maybe((!done).then_some(act(GuideMsg::Next))),
    ]
    .align_y(iced::Alignment::Center);
    let edge = Padding::from([ui::tokens::SP2, ui::tokens::SP3]);
    column![
        container(top).padding(edge),
        container(ui::scroll(look, list))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .height(Length::Fill),
        ui::seam(look),
        container(footer).padding(edge),
    ]
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_scope_keeps_only_step_files_and_remarks() {
        let files = vec![
            FileView {
                path: "src/a.rs".into(),
                ..FileView::default()
            },
            FileView {
                path: "src/b.rs".into(),
                ..FileView::default()
            },
            FileView {
                path: "src/other.rs".into(),
                ..FileView::default()
            },
        ];
        let step = GuideStep {
            title: "Read the update".into(),
            sentences: vec!["Follow the new path.".into()],
            files: vec![
                GuideFile {
                    path: "src/b.rs".into(),
                    start: 8,
                    end: 9,
                    remark: Some("This keeps the result stable.".into()),
                },
                GuideFile {
                    path: "src/a.rs".into(),
                    start: 2,
                    end: 2,
                    remark: None,
                },
                GuideFile {
                    path: "missing.rs".into(),
                    start: 1,
                    end: 1,
                    remark: Some("No longer in the change.".into()),
                },
            ],
        };
        let scope = diff_scope(&files, &step);
        assert_eq!(
            scope
                .files
                .iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            ["src/b.rs", "src/a.rs"]
        );
        assert_eq!(scope.remarks.len(), 1);
        assert_eq!(scope.remarks[0].path, "src/b.rs");
    }
}
