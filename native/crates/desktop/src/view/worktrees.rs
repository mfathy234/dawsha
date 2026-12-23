//! The worktree cleanup dialog: filters, selected rows, branch cleanup and named confirms.

use crate::app::Msg;
use crate::delivery_ui::DeliveryMsg as Dm;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle, Tone};
use crate::worktrees_ui::{self as wt, CleanupAsk, CleanupRow, CleanupState};
use dawsha_workspace::{cleanup_title, Badge, BadgeTone};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

fn act(message: Dm) -> Msg {
    Msg::Delivery(message)
}

fn badge_tone(tone: BadgeTone) -> Tone {
    match tone {
        BadgeTone::Good => Tone::Done,
        BadgeTone::Warn => Tone::Needs,
        BadgeTone::Info => Tone::Muted,
    }
}

fn badge_view(badge: &Badge, look: &Look) -> Element<'static, Msg> {
    ui::chip(look, badge_tone(badge.tone), badge.label.clone()).into()
}

fn filter_chips(state: &CleanupState, look: &Look) -> Element<'static, Msg> {
    let items = state
        .filter_counts()
        .into_iter()
        .map(|(filter, label, count)| {
            ui::segment(
                format!("{label} {count}"),
                state.filter == filter,
                act(Dm::CleanupFilter(filter)),
            )
        })
        .collect();
    ui::segmented(look, SegStyle::Quiet, true, items)
}

fn cleanup_row(entry: CleanupRow, look: &Look) -> Element<'static, Msg> {
    let path = entry.path.clone();
    let lead: Element<'static, Msg> = if entry.removable {
        ui::check(look, "", entry.ticked, move |on| {
            act(Dm::CleanupTick {
                path: path.clone(),
                on,
            })
        })
    } else {
        // A disabled box, so every name starts on one edge; the badge at the end says why.
        ui::check_maybe(look, "", false, None)
    };
    let mut item = ui::list_row(look, entry.branch.clone())
        .lead(ui::Lead::Element(lead))
        .secondary(format!(
            // The mark keeps an Arabic folder name from pulling the size to its own side.
            "{}\u{200E} · {}",
            entry.folder, entry.detail
        ));
    for badge in &entry.badges {
        item = item.trailing(badge_view(badge, look));
    }
    item.into()
}

/// The tallest the list of worktrees grows before it scrolls.
const LIST_HEIGHT: f32 = 320.0;

fn list_body(state: &CleanupState, now: i64, look: &Look) -> Element<'static, Msg> {
    let rows = state.rows(now);
    if rows.is_empty() {
        let message = if state.candidates.is_empty() {
            wt::empty_text(&state.project)
        } else {
            "No worktrees match this filter.".to_string()
        };
        return ui::empty_line(look, message);
    }
    let mut list = Column::new().spacing(ui::tokens::SP1);
    for entry in rows {
        list = list.push(cleanup_row(entry, look));
    }
    ui::scroll_fit(look, list, LIST_HEIGHT)
}

/// The dialog itself: the list, the tools, the branch box and the removal action.
pub(super) fn cleanup_dialog(state: &CleanupState, now: i64, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let plan = state.plan();
    let tools = row![
        ui::check_maybe(
            &look,
            "Select all",
            state.all_shown_ticked(),
            (!state.busy)
                .then(|| Box::new(|on| act(Dm::CleanupAll(on))) as Box<dyn Fn(bool) -> Msg>),
        ),
        filter_chips(state, &look),
        iced::widget::Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, "Refresh")
            .on_press_maybe((!state.busy).then(|| act(Dm::CleanupRefresh))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut content = column![
        ui::t(
            &look,
            Role::Body,
            if state.keep_risky {
                wt::KEEPING_INTRO
            } else {
                wt::CLEANUP_INTRO
            }
        ),
        tools,
        ui::tc(&look, Role::Secondary, Ink::Text2, state.status.clone()),
        list_body(state, now, &look),
    ]
    .spacing(ui::tokens::SP3);
    if wt::can_delete_branches(&plan) {
        content = content.push(ui::check(
            &look,
            wt::branch_box_text(&plan),
            state.delete_branches,
            |on| act(Dm::CleanupBranches(on)),
        ));
    }
    let actions = row![
        iced::widget::Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Default, "Cancel")
            .on_press_maybe((!state.busy).then(|| act(Dm::CloseCleanup))),
        ui::btn(&look, Kind::Danger, state.remove_button()).on_press_maybe(
            (!plan.items.is_empty() && !state.busy).then(|| act(Dm::CleanupPressed)),
        ),
    ]
    .spacing(ui::tokens::SP2);
    ui::dialog_layer(
        &look,
        ui::dialog_card(
            &look,
            640.0,
            column![
                ui::t(&look, Role::DialogTitle, cleanup_title(&state.project)),
                content,
                actions,
            ]
            .spacing(ui::tokens::SP3),
        ),
    )
}

/// The confirmation before removal or before removing work that may be lost.
pub(super) fn cleanup_ask(ask: &CleanupAsk, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let dialog = match ask {
        CleanupAsk::Removal(plan) => removal_dialog(&look, &wt::removal_copy(plan)),
        CleanupAsk::Risks(plan) => match wt::risks_copy(plan) {
            Some(copy) => ui::dialog_frame(
                &look,
                copy.title,
                ui::tc(&look, Role::Body, Ink::Text2, copy.body).into(),
                vec![
                    ui::btn(&look, Kind::Default, "Cancel")
                        .on_press(act(Dm::CancelAsk))
                        .into(),
                    ui::btn(&look, Kind::Danger, copy.button)
                        .on_press(act(Dm::CleanupConfirmRisks))
                        .into(),
                ],
            ),
            None => ui::empty_line(&look, "No risky worktrees need confirmation."),
        },
    };
    ui::dialog_layer(&look, dialog)
}

/// Names every folder that will be deleted; one folder is named on the button too.
fn removal_dialog(look: &Look, copy: &wt::RemovalCopy) -> Element<'static, Msg> {
    let mut folders = Column::new().spacing(ui::tokens::SP2).width(Length::Fill);
    for folder in &copy.folders {
        // The names are what tells them apart; the folder they are in is usually the same.
        let name = wt::folder_name(folder);
        let parent = folder
            .trim_end_matches(['\\', '/'])
            .strip_suffix(name.as_str())
            .unwrap_or_default()
            .to_string();
        folders = folders.push(column![
            ui::tc(look, Role::Mono, Ink::Text, name),
            ui::tc(look, Role::Secondary, Ink::Text3, parent),
        ]);
    }
    let listed = ui::scroll_fit(look, folders, 220.0);
    let body = column![
        ui::tc(look, Role::Body, Ink::Text2, copy.body.clone()),
        listed
    ]
    .spacing(ui::tokens::SP3);
    let button = match copy.folders.as_slice() {
        [only] => format!("Remove {}", ui::fit_text(&wt::folder_name(only), 28)),
        _ => copy.button.clone(),
    };
    ui::dialog_frame(
        look,
        copy.title.clone(),
        body.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(act(Dm::CancelAsk))
                .into(),
            ui::btn(look, Kind::Danger, button)
                .on_press(act(Dm::CleanupConfirm))
                .into(),
        ],
    )
}
