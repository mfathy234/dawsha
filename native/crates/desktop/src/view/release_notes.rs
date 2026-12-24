//! Release notes that came over the network, drawn with the chat's Markdown: no pictures, and only web links open.

use crate::app::sessions::SessionsMsg;
use crate::app::Msg;
use crate::ui::chat_text::{self, Ctx, Marks, REPLY};
use crate::ui::{Ink, Look};
use iced::Element;

pub(super) fn notes(look: &Look, text: &str) -> Element<'static, Msg> {
    let ctx = Ctx {
        look,
        ink: Ink::Text,
        scale: REPLY,
        fill: true,
        room: f32::INFINITY,
        links: &|_| Vec::new(),
        web: &|url| Msg::Sessions(SessionsMsg::OpenLink(url)),
        local: &|_| None,
        copy: &|text| Msg::Sidebar(crate::app::sidebar::SidebarMsg::Copy(text)),
        diagram: &|_, _| None,
        marks: &Marks::default(),
        select: None,
    };
    chat_text::blocks(&ctx, &dawsha_chat::markdown::parse(text))
}
