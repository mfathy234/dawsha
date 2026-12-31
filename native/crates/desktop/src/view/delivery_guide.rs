//! The controls for making and following a pull request guide.

use crate::app::delivery_guide::{GuideMsg, GuideState};
use crate::app::Msg;
use crate::delivery_detail::DetailView;
use crate::delivery_guide::GuideStep;
use crate::delivery_ui::DeliveryMsg;
use crate::pane::Kind as Agent;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

fn act(message: GuideMsg) -> Msg {
    Msg::Delivery(DeliveryMsg::Guide(message))
}

/// The action that opens the guide picker, when the pull request is large enough.
pub(super) fn write_action<'a>(
    state: &'a GuideState,
    view: &'a DetailView,
    look: &Look,
) -> Option<Element<'a, Msg>> {
    if view.files.len() < 3
        || state.saved.is_some()
        || state.writing.is_some()
        || state.failed.is_some()
    {
        return None;
    }
    let button = ui::btn(look, Kind::Default, "Write a guide").on_press(act(GuideMsg::OpenPick));
    let menu = state.pick.as_ref().map(|_| {
        let agents = row![
            ui::btn(look, Kind::Default, "Claude").on_press(act(GuideMsg::Agent(Agent::Claude))),
            ui::btn(look, Kind::Default, "Codex").on_press(act(GuideMsg::Agent(Agent::Codex))),
        ]
        .spacing(ui::tokens::SP1);
        let body = column![
            ui::t(look, Role::Label, "Agent"),
            agents,
            ui::t(look, Role::Label, "Model"),
            ui::btn(look, Kind::Default, "Use the default model")
                .on_press(act(GuideMsg::Model(None))),
            ui::t(
                look,
                Role::Caption,
                "It reads the changes and uses your limits."
            ),
            ui::btn(look, Kind::Primary, "Write the guide").on_press(act(GuideMsg::Write)),
        ]
        .spacing(ui::tokens::SP2);
        container(body)
            .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP3]))
            .width(Length::Shrink)
            .into()
    });
    Some(ui::popover::anchored(
        button,
        menu,
        act(GuideMsg::ClosePick),
    ))
}

/// A writing or failed state above the file list.
pub(super) fn status<'a>(state: &GuideState, look: &Look) -> Option<Element<'a, Msg>> {
    if state.writing.is_some() {
        return Some(
            row![
                ui::spinner::spinner(look),
                ui::line(look, Role::Secondary, Ink::Text3, "Writing the guide..."),
                ui::btn(look, Kind::Ghost, "Cancel").on_press(act(GuideMsg::Cancel)),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
            .into(),
        );
    }
    state.failed.as_ref().map(|reason| {
        row![
            ui::t(look, Role::Body, reason.clone()).width(Length::Fill),
            ui::btn(look, Kind::Ghost, "Try again").on_press(act(GuideMsg::OpenPick)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center)
        .wrap()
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
    let Some(saved) = state.saved.as_ref() else {
        return files;
    };
    let tabs = ui::segmented(
        look,
        ui::SegStyle::Soft,
        true,
        vec![
            ui::segment("Files", !state.shown, act(GuideMsg::Show(false))),
            ui::segment("Guide", state.shown, act(GuideMsg::Show(true))),
        ],
    );
    let content = if state.shown {
        guide_steps(state, saved.steps.as_slice(), look, &view.head_sha)
    } else {
        files
    };
    column![tabs, content]
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .spacing(ui::tokens::SP2)
        .into()
}

fn guide_steps<'a>(
    state: &'a GuideState,
    steps: &'a [GuideStep],
    look: &Look,
    head_sha: &str,
) -> Element<'a, Msg> {
    let current = state.step.min(steps.len().saturating_sub(1));
    let mut list = column![].spacing(ui::tokens::SP1);
    for (index, step) in steps.iter().enumerate() {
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
        let mut label = column![
            ui::t(look, Role::Label, format!("{}. {}", index + 1, step.title)),
            ui::line(look, Role::Caption, Ink::Text3, count),
        ]
        .spacing(ui::tokens::SP_H);
        if index == current {
            for sentence in &step.sentences {
                label = label.push(ui::t(look, Role::Body, sentence.clone()));
            }
        }
        let mut face = row![label.width(Length::Fill)].spacing(ui::tokens::SP2);
        if state
            .saved
            .as_ref()
            .is_some_and(|saved| saved.reviewed.contains(&index))
        {
            face = face.push(ui::icon_ink(
                look,
                ui::icons::CHECK,
                ui::tokens::ICON_SM,
                Ink::Text3,
            ));
        }
        list = list.push(ui::press_row_calm(
            look,
            face,
            index == current,
            act(GuideMsg::Step(index)),
        ));
    }
    let last = current + 1 == steps.len();
    let mut footer = row![
        ui::btn(look, Kind::Ghost, "Back")
            .on_press_maybe((current > 0).then_some(act(GuideMsg::Back))),
        Space::new().width(Length::Fill),
        ui::btn(
            look,
            Kind::Primary,
            if last { "Reviewed" } else { "Reviewed, next" },
        )
        .on_press(act(GuideMsg::Next)),
    ]
    .align_y(iced::Alignment::Center);
    if steps.is_empty() {
        footer = row![ui::line(
            look,
            Role::Body,
            Ink::Text3,
            "No guide steps yet."
        )];
    }
    let byline = ui::t(
        look,
        Role::Caption,
        format!(
            "Written by {}. It can be wrong.",
            state
                .saved
                .as_ref()
                .map_or("an agent", |saved| saved.by.as_str())
        ),
    );
    let mut content = column![byline].spacing(ui::tokens::SP2);
    if state.stale(head_sha) {
        content = content.push(
            row![
                ui::tc(
                    look,
                    Role::Body,
                    Ink::Needs,
                    "The pull request changed since this was written.",
                ),
                ui::btn(look, Kind::Ghost, "Write it again")
                    .size(ui::Size::Sm)
                    .on_press(act(GuideMsg::OpenPick)),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center)
            .wrap(),
        );
    }
    content = content.push(ui::scroll(look, list));
    content
        .push(footer)
        .height(Length::Fill)
        .spacing(ui::tokens::SP2)
        .into()
}
