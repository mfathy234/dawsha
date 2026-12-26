//! The line of counts at the top of In chat: what the session has, each leading to its section.

use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg};
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{container, row};
use iced::{Alignment, Element, Length, Padding};

/// One count: the number, the words after it, and whether something of it is still running.
struct Count {
    value: String,
    label: &'static str,
    running: bool,
}

/// Every kind with something to count, in the person's order; `empty` are those listed as "Nothing yet".
pub(super) fn counts(
    app: &App,
    look: &Look,
    helpers: (usize, usize),
    empty: &[ChatCard],
) -> Option<Element<'static, Msg>> {
    let font = ui::fonts::ui_semi();
    let mut items = Vec::new();
    for kind in &app.settings.sessions.chat_order {
        if empty.contains(kind) {
            continue;
        }
        let Some(count) = count(app, *kind, helpers) else {
            continue;
        };
        let width = ui::text_width(&count.value, Role::CardTitle, Some(font));
        let number = container(ui::live::count_up(
            font,
            look.p.text,
            count.value,
            app.panel.session.ui.moving(),
        ))
        .width(Length::Fixed(width.ceil() + 1.0));
        let mut line = row![].spacing(5).align_y(Alignment::Center);
        if count.running {
            line = line.push(ui::spinner::working(look));
        }
        let line = line
            .push(number)
            .push(ui::line(look, Role::Secondary, Ink::Text2, count.label));
        let ink = look.p.text2;
        items.push(
            ui::press::press(line)
                .padding(0)
                .ring(ui::tokens::R_MICRO)
                .key(("in-chat-count", kind.id()))
                .on_press(Msg::InChat(InChatMsg::GoTo(*kind)))
                .words(ink, ink)
                .into(),
        );
    }
    (!items.is_empty()).then(|| {
        let line = iced::widget::Row::with_children(items)
            .spacing(ui::tokens::SP4)
            .wrap()
            .vertical_spacing(ui::tokens::SP1);
        container(line)
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .into()
    })
}

/// `helpers` is how many are running and how many there are.
fn count(app: &App, kind: ChatCard, helpers: (usize, usize)) -> Option<Count> {
    let inventory = &app.panel.session.inventory;
    let plain = |value: usize, one: &'static str, many: &'static str| {
        (value > 0).then(|| Count {
            value: value.to_string(),
            label: if value == 1 { one } else { many },
            running: false,
        })
    };
    match kind {
        ChatCard::Todo => {
            let done = inventory
                .plan
                .iter()
                .filter(|step| step.status == "completed")
                .count();
            let (done, all) = if inventory.plan.is_empty() {
                app.chat.todo.as_ref().map(|todo| (todo.done, todo.total))?
            } else {
                (done, inventory.plan.len())
            };
            Some(Count {
                value: format!("{done}/{all}"),
                label: "to-do",
                running: false,
            })
        }
        ChatCard::Connectors => plain(
            inventory.connectors.iter().map(|entry| entry.calls).sum(),
            "call",
            "calls",
        ),
        ChatCard::Files => plain(inventory.files.len(), "file", "files"),
        ChatCard::Commands => plain(inventory.commands.count, "command", "commands"),
        ChatCard::Skills => plain(inventory.skills.len(), "skill", "skills"),
        ChatCard::Artifacts => plain(inventory.artifacts.len(), "artifact", "artifacts"),
        ChatCard::Pulls => plain(inventory.pulls.len(), "pull request", "pull requests"),
        ChatCard::Helpers => {
            let (running, all) = helpers;
            if running > 0 {
                plain(running, "helper running", "helpers running").map(|count| Count {
                    running: true,
                    ..count
                })
            } else {
                plain(all, "helper", "helpers")
            }
        }
        ChatCard::Ports => plain(super::ports::session_ports(app).len(), "port", "ports"),
    }
}
