//! The pull request controls on an agent pane's header: the PR status line, Fix CI, and merge-when-green, plus the merge confirm
//! that names the pull request. The rules are in `pr_watch_ui`.

use super::dialogs::modal;
use super::widgets::{bold, control, primary};
use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::pr_watch_ui::{self as pw, PrWatchMsg, FIX_CI_LABEL, MERGE_TITLE};
use crate::theme::Palette;
use dawsha_devops::watch_text::pr_line;
use iced::widget::{button, column, row, text, Space};
use iced::{Element, Length, Padding};

fn act(message: PrWatchMsg) -> Msg {
    Msg::PrWatch(message)
}

fn small(label: String, p: Palette, on_press: Option<Msg>) -> Element<'static, Msg> {
    button(text(label).size(11))
        .padding(Padding::from([2.0, 8.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe(on_press)
        .into()
}

/// The PR status line, Fix CI and merge-when-green for a pane, or nothing when the session has no pull request.
pub(super) fn header_items(app: &App, pane: &Pane, p: Palette) -> Vec<Element<'static, Msg>> {
    let key = pane.snapshot.session.0.to_string();
    let Some(state) = app.pr_watch.states.get(&key) else {
        return Vec::new();
    };
    let status_color = if state.failed_count > 0 {
        p.err
    } else {
        p.text3
    };
    let mut items: Vec<Element<'static, Msg>> =
        vec![text(pr_line(state)).size(11).color(status_color).into()];
    if pw::fix_failed(Some(state)).is_some() {
        let busy = app.pr_watch.fixing.contains(&key);
        let press = (!busy).then(|| act(PrWatchMsg::Fix(key.clone())));
        items.push(small(FIX_CI_LABEL.to_string(), p, press));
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
        items.push(small(label, p, Some(act(message))));
    }
    items
}

/// The merge-when-green confirm, when one is waiting for an answer.
pub(super) fn merge_confirm(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let ask = app.pr_watch.ask.as_ref()?;
    let card = column![
        text(MERGE_TITLE).size(16).font(bold()).color(p.text),
        text(ask.body.clone()).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(PrWatchMsg::CancelAsk)),
            button(text(ask.confirm_label.clone()).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| primary(p, status))
                .on_press(act(PrWatchMsg::ConfirmMerge)),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    Some(modal(card, p))
}
