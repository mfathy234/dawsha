//! Pull request status and actions shown in an agent pane header, plus the merge confirmation.

use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::pr_watch_ui::{self as pw, PrWatchMsg, FIX_CI_LABEL, MERGE_TITLE};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_devops::watch_text::pr_line;
use iced::Element;

fn act(message: PrWatchMsg) -> Msg {
    Msg::PrWatch(message)
}

fn small(label: String, look: &Look, on_press: Option<Msg>) -> Element<'static, Msg> {
    ui::btn(look, Kind::Ghost, label)
        .size(ui::Size::Sm)
        .on_press_maybe(on_press)
        .into()
}

/// Pull request status and actions for a pane, or nothing when the session has no pull request.
pub(super) fn header_items(app: &App, pane: &Pane, look: &Look) -> Vec<Element<'static, Msg>> {
    let key = pane.snapshot.session.0.to_string();
    let Some(state) = app.pr_watch.states.get(&key) else {
        return Vec::new();
    };
    let tone = if state.failed_count > 0 {
        Tone::Error
    } else {
        Tone::Muted
    };
    let mut items: Vec<Element<'static, Msg>> = vec![ui::chip(look, tone, pr_line(state)).into()];
    if pw::fix_failed(Some(state)).is_some() {
        let busy = app.pr_watch.fixing.contains(&key);
        let press = (!busy).then(|| act(PrWatchMsg::Fix(key.clone())));
        items.push(small(FIX_CI_LABEL.to_string(), look, press));
    }
    if pw::can_merge(Some(state)) {
        let armed = app.pr_watch.armed.contains_key(&key);
        let (label, message) = if armed {
            (
                format!("Merge armed #{}", state.number),
                PrWatchMsg::DisarmMerge(key.clone()),
            )
        } else {
            (
                "Merge when green".to_string(),
                PrWatchMsg::AskMerge(key.clone()),
            )
        };
        items.push(small(label, look, Some(act(message))));
    }
    items
}

/// The merge-when-green confirm, when one is waiting for an answer.
pub(super) fn merge_confirm(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    let ask = app.pr_watch.ask.as_ref()?;
    let body = ui::tc(&look, Role::Body, Ink::Text2, ask.body.clone());
    let actions = vec![
        ui::btn(&look, Kind::Default, "Cancel")
            .on_press(act(PrWatchMsg::CancelAsk))
            .into(),
        ui::btn(&look, Kind::Primary, ask.confirm_label.clone())
            .on_press(act(PrWatchMsg::ConfirmMerge))
            .into(),
    ];
    Some(ui::dialog_layer(
        &look,
        ui::dialog_frame(&look, MERGE_TITLE, body.into(), actions),
    ))
}
