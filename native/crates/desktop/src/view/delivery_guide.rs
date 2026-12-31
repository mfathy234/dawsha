//! The controls for making and following a pull request guide.

use crate::app::delivery_guide::{GuideMsg, GuideState};
use crate::app::Msg;
use crate::delivery_detail::DetailView;
use crate::delivery_ui::DeliveryMsg;
use crate::pane::Kind as Agent;
use crate::ui::{self, Kind, Look, Role};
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
    if view.files.len() < 3 || state.saved.is_some() {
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
