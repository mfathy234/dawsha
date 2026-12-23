//! The question asked before a collection's scripts run on this computer.

use crate::app::http::{HttpMsg, TrustAsk};
use crate::app::Msg;
use crate::ui;
use iced::widget::column;
use iced::Element;

pub(super) fn trust_question<'a>(
    look: &ui::Look,
    content: Element<'a, Msg>,
    ask: &TrustAsk,
) -> Element<'a, Msg> {
    let skip = Msg::Http(HttpMsg::TrustScripts(false));
    let body = column![
        ui::tc(
            look,
            ui::Role::Body,
            ui::Ink::Text,
            format!("Allow scripts in “{}” to run?", ui::dialog::shorten(&ask.name, 40)),
        ),
        ui::tc(
            look,
            ui::Role::Body,
            ui::Ink::Text2,
            "Scripts can send requests and use this workspace’s variables. Trust is saved on this machine only.",
        ),
    ]
    .spacing(ui::tokens::SP2);
    let dialog = ui::dialog_frame(
        look,
        "Trust collection scripts",
        body.into(),
        vec![
            ui::btn(look, ui::Kind::Default, "Skip scripts")
                .on_press(skip.clone())
                .into(),
            ui::btn(look, ui::Kind::Primary, "Trust collection")
                .on_press(Msg::Http(HttpMsg::TrustScripts(true)))
                .into(),
        ],
    );
    ui::modal(look, content, dialog, skip)
}
