//! The sessions a pending "Ask agent" question can go to.

use crate::app::{ask_sessions, short_name, App, Msg, PendingAsk, LAUNCHERS};
use crate::theme::Palette;
use crate::ui::{self, Anchor, Lead, Look};
use iced::Element;

/// The open sessions, then a new one of each agent; code questions only go to an open session.
pub(super) fn ask_menu<'a>(app: &'a App, ask: &PendingAsk, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let open = ask_sessions(app, ask.folder.as_deref());
    let title = if open.is_empty() {
        "No session is open"
    } else {
        "Send to session"
    };
    let mut items = vec![ui::menu_group(&look, title)];
    for index in &open {
        let pane = &app.panes[*index];
        items.push(ui::menu_item(
            &look,
            Lead::None,
            pane.name.clone(),
            None,
            false,
            Some(Msg::AskAgentTo(pane.snapshot.session)),
        ));
    }
    if !ask.code {
        if !open.is_empty() {
            items.push(ui::menu_separator(&look));
        }
        for (index, (kind, _, _)) in LAUNCHERS.iter().enumerate() {
            if kind.agent().is_some() {
                items.push(ui::menu_item(
                    &look,
                    Lead::None,
                    format!("New {} session", short_name(*kind)),
                    None,
                    false,
                    Some(Msg::StartAskAgent(index)),
                ));
            }
        }
    }
    ui::popup_layer(
        ui::menu(&look, 280.0, items),
        Anchor::TopEnd(ui::tokens::SP4),
        Msg::CancelAskAgent,
    )
}
