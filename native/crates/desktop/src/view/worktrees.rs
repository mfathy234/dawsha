//! The Clean up worktrees dialog: the project's linked worktrees with badges, the filter chips, a tick per row, the branch box,
//! and the two confirms (the removal, and the extra one when work may be lost). Its rules are in `worktrees_ui`.

use super::dialogs::modal;
use super::widgets::{bold, control, danger};
use crate::app::Msg;
use crate::delivery_ui::DeliveryMsg as Dm;
use crate::theme::Palette;
use crate::worktrees_ui::{self as wt, CleanupAsk, CleanupRow, CleanupState};
use dawsha_workspace::{cleanup_title, Badge, BadgeTone};
use iced::widget::{button, checkbox, column, container, row, scrollable, text, Column, Space};
use iced::{Border, Color, Element, Length, Padding};

/// The width of the dialog card in pixels.
const CARD_WIDTH: f32 = 720.0;
/// The height of the list in pixels.
const LIST_HEIGHT: f32 = 320.0;

fn act(message: Dm) -> Msg {
    Msg::Delivery(message)
}

fn tone_color(tone: BadgeTone, p: Palette) -> Color {
    match tone {
        BadgeTone::Good => p.working,
        BadgeTone::Warn => p.needs,
        BadgeTone::Info => p.text3,
    }
}

fn badge_view(badge: &Badge, p: Palette) -> Element<'static, Msg> {
    text(badge.label.clone())
        .size(11)
        .color(tone_color(badge.tone, p))
        .into()
}

fn filter_chips(state: &CleanupState, p: Palette) -> Element<'static, Msg> {
    let chips = state
        .filter_counts()
        .into_iter()
        .map(|(filter, label, count)| {
            let on = state.filter == filter;
            button(text(format!("{label} {count}")).size(12))
                .padding(Padding::from([3.0, 10.0]))
                .style(move |_, status| control(p, status, on))
                .on_press(act(Dm::CleanupFilter(filter)))
                .into()
        });
    row(chips.collect::<Vec<Element<'static, Msg>>>())
        .spacing(6)
        .into()
}

fn cleanup_row(entry: CleanupRow, p: Palette) -> Element<'static, Msg> {
    let path = entry.path.clone();
    let check =
        checkbox(entry.ticked).on_toggle_maybe(entry.removable.then_some(move |on: bool| {
            act(Dm::CleanupTick {
                path: path.clone(),
                on,
            })
        }));
    let names = column![
        text(entry.branch.clone())
            .size(13)
            .font(bold())
            .color(p.text),
        text(entry.folder.clone()).size(11).color(p.text3),
    ]
    .width(Length::FillPortion(3));
    let badges = row(entry
        .badges
        .iter()
        .map(|badge| badge_view(badge, p))
        .collect::<Vec<_>>())
    .spacing(6)
    .width(Length::FillPortion(3));
    let detail = text(entry.detail.clone())
        .size(11)
        .color(p.text3)
        .width(Length::FillPortion(2));
    container(
        row![check, names, badges, detail]
            .spacing(10)
            .align_y(iced::Alignment::Center),
    )
    .padding(Padding::from([6.0, 8.0]))
    .style(move |_| container::Style {
        background: None,
        border: Border {
            color: p.line,
            width: 0.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn list_body(state: &CleanupState, now: i64, p: Palette) -> Element<'static, Msg> {
    let rows = state.rows(now);
    let body: Column<'static, Msg> = if rows.is_empty() {
        let message = if state.candidates.is_empty() {
            wt::empty_text(&state.project)
        } else {
            "No worktrees match this filter.".to_string()
        };
        Column::new().push(text(message).size(12).color(p.text2))
    } else {
        Column::with_children(rows.into_iter().map(|entry| cleanup_row(entry, p))).spacing(2)
    };
    scrollable(body).height(Length::Fixed(LIST_HEIGHT)).into()
}

/// The dialog itself: the list, the tools, the branch box and the footer with the count on the removal button.
pub(super) fn cleanup_dialog(state: &CleanupState, now: i64, p: Palette) -> Element<'static, Msg> {
    let plan = state.plan();
    let all_ticked = state.all_shown_ticked();
    let mut footer = row![Space::new().width(Length::Fill)]
        .spacing(8)
        .align_y(iced::Alignment::Center);
    footer = footer.push(
        button(text("Cancel").size(13))
            .padding(Padding::from([5.0, 12.0]))
            .style(move |_, status| control(p, status, false))
            .on_press_maybe((!state.busy).then(|| act(Dm::CloseCleanup))),
    );
    footer = footer.push(
        button(text(state.remove_button()).size(13).font(bold()))
            .padding(Padding::from([5.0, 12.0]))
            .style(move |_, status| danger(p, status))
            .on_press_maybe(
                (!plan.items.is_empty() && !state.busy).then(|| act(Dm::CleanupPressed)),
            ),
    );
    let branches = wt::can_delete_branches(&plan).then(|| {
        checkbox(state.delete_branches)
            .label(wt::branch_box_text(&plan))
            .size(14)
            .text_size(12)
            .on_toggle(|on: bool| act(Dm::CleanupBranches(on)))
    });
    let tools = row![
        checkbox(all_ticked)
            .on_toggle_maybe((!state.busy).then_some(|on: bool| act(Dm::CleanupAll(on)))),
        filter_chips(state, p),
        Space::new().width(Length::Fill),
        button(text("Refresh").size(12))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press_maybe((!state.busy).then(|| act(Dm::CleanupRefresh))),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center);
    let mut card = column![
        text(cleanup_title(&state.project))
            .size(16)
            .font(bold())
            .color(p.text),
        text(wt::CLEANUP_INTRO).size(12).color(p.text2),
        tools,
        text(state.status.clone()).size(12).color(p.text2),
        list_body(state, now, p),
    ]
    .spacing(10)
    .width(Length::Fixed(CARD_WIDTH));
    if let Some(branches) = branches {
        card = card.push(branches);
    }
    card = card.push(footer);
    modal(card, p)
}

/// The confirm before the removal, or before the removal of work that may be lost. It names the folders or the risks.
pub(super) fn cleanup_ask(ask: &CleanupAsk, p: Palette) -> Element<'static, Msg> {
    let (title, body, button_label, on_press) = match ask {
        CleanupAsk::Removal(plan) => {
            let copy = wt::removal_copy(plan);
            let folders = copy.folders.join("\n");
            (
                copy.title,
                format!("{}\n{folders}", copy.body),
                copy.button,
                act(Dm::CleanupConfirm),
            )
        }
        CleanupAsk::Risks(plan) => match wt::risks_copy(plan) {
            Some(copy) => (
                copy.title.to_string(),
                copy.body,
                copy.button,
                act(Dm::CleanupConfirmRisks),
            ),
            None => (
                String::new(),
                String::new(),
                String::new(),
                act(Dm::CancelAsk),
            ),
        },
    };
    let card = column![
        text(title).size(16).font(bold()).color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(Dm::CancelAsk)),
            button(text(button_label).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| danger(p, status))
                .on_press(on_press),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    modal(card, p)
}
