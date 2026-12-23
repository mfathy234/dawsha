//! The choice shown when the workspace files changed under unsaved work.

use crate::app::http::{DiskAsk, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui;
use iced::widget::{container, row};
use iced::Element;
use serde_json::Value;

/// The conflicting request's name, the open one first.
fn name(state: &HttpState) -> String {
    let conflicts = &state.disk_state.conflicts;
    let id = state
        .request_tab_id
        .as_ref()
        .filter(|id| conflicts.contains(id))
        .or_else(|| conflicts.first());
    if id == state.request_tab_id.as_ref() {
        return state.request_name.clone();
    }
    id.and_then(|id| state.request_tabs.get(id))
        .and_then(|tab| serde_json::from_str::<Value>(&tab.editor_text).ok())
        .and_then(|request| request["name"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "a request".to_owned())
}

pub(super) fn banner<'a>(state: &HttpState, look: &ui::Look) -> Option<Element<'a, Msg>> {
    let choice = |label: &'static str, message: HttpMsg| {
        ui::btn(look, ui::Kind::Default, label).on_press(Msg::Http(message))
    };
    let (sentence, keep, keep_message) = if state.disk_state.held {
        (
            "The HTTP workspace changed on disk, so your last change was not saved.".to_owned(),
            "Overwrite…",
            HttpMsg::DiskAsk(Some(DiskAsk::Overwrite)),
        )
    } else if state.disk_state.conflicts.is_empty() {
        return None;
    } else {
        (
            format!(
                "“{}” changed on disk while you were editing it.",
                ui::dialog::shorten(&name(state), 40)
            ),
            "Keep my edits",
            HttpMsg::DiskKeep,
        )
    };
    let actions = row![
        choice("Load disk version", HttpMsg::DiskAsk(Some(DiskAsk::Load))),
        choice(keep, keep_message),
    ]
    .spacing(ui::tokens::SP2);
    Some(
        container(ui::callout(
            look,
            ui::Severity::Warning,
            sentence,
            Some(actions.into()),
        ))
        .padding(ui::tokens::SP2)
        .into(),
    )
}

pub(super) fn question<'a>(
    state: &HttpState,
    look: &ui::Look,
    content: Element<'a, Msg>,
    ask: DiskAsk,
) -> Element<'a, Msg> {
    let item = if state.disk_state.conflicts.is_empty() {
        "my changes".to_owned()
    } else {
        name(state)
    };
    let (verb, kind, text) = match ask {
        DiskAsk::Load => (
            ui::Verb::Discard,
            "edits",
            "will be dropped, with every other unsaved edit, and the files on disk are shown.",
        ),
        DiskAsk::Overwrite if state.disk_state.held => (
            ui::Verb::Overwrite,
            "files",
            "replace the HTTP workspace on disk. What was changed or added there since is lost.",
        ),
        DiskAsk::Overwrite => (
            ui::Verb::Overwrite,
            "request",
            "was changed on disk by something else. Saving replaces that version with yours.",
        ),
    };
    let item = match ask {
        DiskAsk::Overwrite if state.disk_state.held => "HTTP workspace".to_owned(),
        _ => item,
    };
    let cancel = Msg::Http(HttpMsg::DiskAsk(None));
    let dialog = ui::confirm(
        look,
        verb,
        kind,
        &item,
        text,
        Msg::Http(HttpMsg::DiskConfirm),
        cancel.clone(),
    );
    ui::modal(look, content, dialog, cancel)
}
