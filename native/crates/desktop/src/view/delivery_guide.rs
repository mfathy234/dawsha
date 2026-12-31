//! The controls for making and following a pull request guide.

use crate::app::delivery_guide::{GuideMsg, GuideState};
use crate::app::Msg;
use crate::delivery_detail::DetailView;
use crate::delivery_ui::DeliveryMsg;
use crate::pane::Kind as Agent;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, row};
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
