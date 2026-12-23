//! The HTTP screen's save dialog and the questions of the mock servers page.

use crate::app::http::mocks::MockMsg;
use crate::app::http::tree_ops::{SaveAs, TreeMsg};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, Look};
use iced::widget::{column, row};
use iced::{Element, Length};

/// The open mock question and what closes it.
pub(super) fn mock_question<'a>(
    state: &'a HttpState,
    look: &Look,
) -> Option<(Element<'a, Msg>, Msg)> {
    let cancel = Msg::Http(HttpMsg::Mock(MockMsg::Cancel));
    let mocks = &state.mocks;
    if let Some(panel) = mocks.delete.as_deref().and_then(|id| mocks.panel(id)) {
        let running = if panel.live.is_some() {
            "It is stopped first. "
        } else {
            ""
        };
        let dialog = ui::confirm(
            look,
            ui::Verb::Delete,
            "mock server",
            &panel.name,
            &format!("is deleted. {running}The collection and its examples are not touched."),
            Msg::Http(HttpMsg::Mock(MockMsg::ConfirmDelete)),
            cancel.clone(),
        );
        return Some((dialog, cancel));
    }
    let panel = mocks
        .remove_route
        .as_deref()
        .and_then(|id| mocks.panel(id))?;
    let dialog = ui::confirm(
        look,
        ui::Verb::Remove,
        "route",
        &panel.route()?.label(),
        &format!(
            "is removed from the collection \"{}\", so the mock stops answering it. The request is deleted with it unless it has other examples.",
            panel.collection
        ),
        Msg::Http(HttpMsg::Mock(MockMsg::ConfirmRemoveRoute)),
        cancel.clone(),
    );
    Some((dialog, cancel))
}

/// Asks where a request that has no collection is saved.
pub(super) fn save_dialog<'a>(
    look: &Look,
    content: Element<'a, Msg>,
    ask: &'a SaveAs,
) -> Element<'a, Msg> {
    let send = |message| Msg::Http(HttpMsg::Tree(message));
    let new_label = "New collection…";
    let chosen = ask
        .targets
        .get(ask.chosen)
        .map_or(new_label, |target| target.0.as_str());
    let anchor = ui::http_buttons::drop_button(
        look,
        None,
        ui::fit_text(chosen, 36),
        Length::Fill,
        send(TreeMsg::SaveList(!ask.list_open)),
    );
    let popup = ask.list_open.then(|| {
        let items = ask
            .targets
            .iter()
            .map(|target| target.0.as_str())
            .chain([new_label])
            .enumerate()
            .map(|(at, label)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    label,
                    None,
                    at == ask.chosen,
                    Some(send(TreeMsg::SaveTarget(at))),
                )
            })
            .collect();
        ui::menu(look, 320.0, items)
    });
    let cancel = send(TreeMsg::SaveCancel);
    let mut body = column![
        ui::line(look, ui::Role::SectionTitle, ui::Ink::Text, "Save request"),
        ui::line(look, ui::Role::Secondary, ui::Ink::Text3, "Request name"),
        ui::field(look, "Request name", ask.name.clone())
            .on_input(move |name| Msg::Http(HttpMsg::Tree(TreeMsg::SaveName(name))))
            .on_submit(send(TreeMsg::SaveConfirm)),
        ui::line(look, ui::Role::Secondary, ui::Ink::Text3, "Save to"),
        ui::hung_menu(anchor, popup, send(TreeMsg::SaveList(false))),
    ]
    .spacing(ui::tokens::SP2);
    if ask.chosen >= ask.targets.len() {
        body = body.push(
            ui::field(look, "Collection name", ask.collection_name.clone())
                .on_input(move |name| Msg::Http(HttpMsg::Tree(TreeMsg::SaveCollectionName(name))))
                .on_submit(send(TreeMsg::SaveConfirm)),
        );
    }
    body = body.push(
        row![
            iced::widget::Space::new().width(Length::Fill),
            ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(cancel.clone()),
            ui::btn(look, ui::Kind::Primary, "Save request").on_press(send(TreeMsg::SaveConfirm)),
        ]
        .spacing(ui::tokens::SP2),
    );
    ui::modal(look, content, ui::dialog_card(look, 380.0, body), cancel)
}
