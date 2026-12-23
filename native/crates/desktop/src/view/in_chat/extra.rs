//! The Commands and Dev ports cards, the row menus and the "Continue in a new session" dialog.

use super::{card, clock, empty};
use crate::app::in_chat::CONTINUE_ID;
use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Ink, Kind, Lead, Look, Role, Tone};
use dawsha_services::dev_port_actions::visible_ports;
use iced::widget::{column, container, Column};
use iced::{Element, Length};

/// Commands listed before "Show all".
const SHOWN: usize = 12;
const MENU: f32 = 220.0;
const DIALOG_HEIGHT: f32 = 320.0;

fn chat(message: InChatMsg) -> Msg {
    Msg::InChat(message)
}

pub(super) fn commands_card(look: &Look, state: &SessionState) -> Element<'static, Msg> {
    let commands = &state.inventory.commands;
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if commands.count == 0 {
        content = content.push(empty(look, "No commands run yet."));
    }
    let shown = if state.ui.all_commands {
        commands.recent.len()
    } else {
        SHOWN.min(commands.recent.len())
    };
    for run in &commands.recent[..shown] {
        let title = if run.description.is_empty() {
            &run.text
        } else {
            &run.description
        };
        let mut row = ui::list_row(look, title.clone())
            .light()
            .lead(Lead::Icon(icons::TERMINAL))
            .meta(clock(run.at_ms))
            .on_press(chat(InChatMsg::Menu(vec![(
                "Copy command",
                RowAction::Copy(run.text.clone()),
            )])));
        if !run.description.is_empty() {
            row = row.secondary(run.text.clone());
        }
        if run.by_helper {
            row = row.trailing(ui::chip(look, Tone::Muted, "helper").size(ui::ChipSize::Sm));
        }
        if run.failed {
            row = row.trailing(ui::chip(look, Tone::Error, "failed").size(ui::ChipSize::Sm));
        }
        content = content.push(row);
    }
    if shown < commands.recent.len() {
        content = content.push(
            ui::btn(
                look,
                Kind::Ghost,
                format!("Show all {}", commands.recent.len()),
            )
            .size(ui::Size::Sm)
            .on_press(chat(InChatMsg::AllCommands)),
        );
    }
    let count = match (commands.count, commands.failed) {
        (0, _) => String::new(),
        (count, 0) => count.to_string(),
        (count, failed) => format!("{count} · {failed} failed"),
    };
    card(look, state, ChatCard::Commands, count, false, content)
}

/// The dev servers the focused session holds.
pub(super) fn ports_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let session = app
        .panes
        .get(app.focused)
        .map(|pane| pane.snapshot.session.0.to_string());
    let ports: Vec<_> = app.services.ports.as_ref().map_or_else(Vec::new, |found| {
        visible_ports(&found.ports, false)
            .into_iter()
            .filter(|port| port.tab_id.is_some() && port.tab_id == session)
            .collect()
    });
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if ports.is_empty() {
        content = content
            .push(empty(look, "No dev servers running in this session."))
            .push(empty(
                look,
                "A server you start here shows up with its address.",
            ));
    }
    let count = if ports.is_empty() {
        String::new()
    } else {
        ports.len().to_string()
    };
    for port in ports {
        let scheme = if port.https { "https" } else { "http" };
        let url = format!("{scheme}://localhost:{}", port.port);
        content = content.push(
            ui::list_row(look, format!("localhost:{}", port.port))
                .lead(Lead::Icon(icons::PLUG))
                .secondary(port.name.clone())
                .on_press(Msg::OpenExternal(url)),
        );
    }
    card(
        look,
        &app.panel.session,
        ChatCard::Ports,
        count,
        false,
        content,
    )
}

fn menu<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (entries, at) = app.panel.session.ui.menu.as_ref()?;
    let items: Vec<Element<'a, Msg>> = entries
        .iter()
        .map(|(label, action)| {
            ui::menu_item(
                look,
                Lead::None,
                *label,
                None,
                false,
                Some(chat(InChatMsg::Do(action.clone()))),
            )
        })
        .collect();
    let tall = 34.0 * items.len() as f32 + 8.0;
    let x = at.x.min(app.window.width - MENU - ui::tokens::SP2).max(0.0);
    let y =
        at.y.min(app.window.height - tall - ui::tokens::SP2)
            .max(0.0);
    Some(ui::popup_layer(
        ui::menu(look, MENU, items),
        ui::Anchor::At(x, y),
        chat(InChatMsg::CloseMenu),
    ))
}

fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let next = app.panel.session.ui.next.as_ref()?;
    let agent = crate::app::LAUNCHERS[next.launcher].0.label();
    let editor = iced::widget::text_editor(&next.message)
        .id(CONTINUE_ID)
        .on_action(|action| chat(InChatMsg::ContinueEdit(action)))
        .height(Length::Fixed(DIALOG_HEIGHT))
        .size(Role::Body.metrics().0)
        .font(Role::Body.metrics().2)
        .style({
            let look = *look;
            move |_, status| ui::field_area_style(&look, status)
        });
    let mut body = column![
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "This is the first message of the new session. It starts in the same folder. Edit it freely; this session keeps running."
        ),
        container(editor).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(error) = &next.error {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let actions = vec![
        ui::btn(look, Kind::Ghost, "Cancel")
            .on_press(chat(InChatMsg::ContinueCancel))
            .into(),
        ui::btn(look, Kind::Primary, format!("Start {agent} with this"))
            .on_press(chat(InChatMsg::ContinueStart))
            .into(),
    ];
    let frame = ui::dialog_frame(look, "Continue in a new session", body.into(), actions);
    Some(ui::dialog::dialog_layer(look, frame))
}

fn replace_export<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let (_, name) = app.panel.usage.replace.as_ref()?;
    let body = ui::confirm(
        look,
        ui::Verb::Overwrite,
        "file",
        name,
        "is already in that folder and will be replaced by this export.",
        Msg::UsageExportReplace(true),
        Msg::UsageExportReplace(false),
    );
    Some(ui::dialog::dialog_layer(look, body))
}

/// The open row menu and dialog, to draw over the window.
pub(in crate::view) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    menu(app, look)
        .into_iter()
        .chain(dialog(app, look))
        .chain(replace_export(app, look))
        .collect()
}
