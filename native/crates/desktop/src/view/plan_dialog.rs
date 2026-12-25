//! A plan kept outside the project, shown read-only over the window.

use crate::app::sessions::SessionsMsg;
use crate::app::{App, Msg};
use crate::panel::InChatMsg;
use crate::ui::chat_text::{self, Ctx, Marks, REPLY};
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 720.0;
const HEIGHT: f32 = 440.0;

pub(super) fn layer<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let plan = app.panel.session.ui.plan.as_ref()?;
    let links = |_: &str| Vec::new();
    let web = |url| Msg::Sessions(SessionsMsg::OpenLink(url));
    let local = |_: &str| None;
    let copy = |text| Msg::InChat(InChatMsg::Do(crate::panel::RowAction::Copy(text)));
    let drawing = |_: &str, _: &str| None;
    let marks = Marks::default();
    let ctx = Ctx {
        look,
        ink: Ink::Text,
        scale: REPLY,
        fill: true,
        room: f32::INFINITY,
        links: &links,
        web: &web,
        local: &local,
        copy: &copy,
        diagram: &drawing,
        marks: &marks,
        select: None,
    };
    let close = ui::btn(look, Kind::Primary, "Close").on_press(Msg::InChat(InChatMsg::ClosePlan));
    let body = column![
        ui::t(look, Role::SectionTitle, plan.title.clone()),
        ui::scroll_fit(look, chat_text::blocks(&ctx, &plan.blocks), HEIGHT),
        row![Space::new().width(Length::Fill), close],
    ]
    .spacing(ui::tokens::SP4);
    Some(ui::dialog_layer(look, ui::dialog_card(look, WIDTH, body)))
}
