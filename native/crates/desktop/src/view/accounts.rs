//! The Accounts tab: the saved Claude accounts with their limits, and Switch, Remove and Save current.

use super::panel::note;
use super::widgets::control;
use crate::accounts_view::{AccountRow, AccountsView, LimitBar};
use crate::app::{App, Msg};
use crate::panel::Confirm;
use crate::services::AccountOp;
use crate::settings::Theme;
use crate::theme::{Palette, RADIUS_CONTROL};
use iced::widget::{button, column, container, row, text, Column, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// Width of a limit bar's track.
const TRACK_WIDTH: f32 = 120.0;
/// Height of a limit bar.
const TRACK_HEIGHT: f32 = 4.0;
/// Used share from which a limit bar shows as high.
const HIGH_USE: f64 = 80.0;
/// Used share from which a limit bar shows as full.
const FULL_USE: f64 = 95.0;
/// The message shown while the add flow is only in the Dawsha app.
const ADD_HINT: &str = "Add an account in the Dawsha app for now.";

pub(super) fn accounts_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let accounts = &app.panel.accounts;
    let busy = accounts.busy;
    let light = app.settings.theme == Theme::Light;
    let mut body = Column::new().spacing(12);
    if let Some(error) = &accounts.error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    if let Some(message) = &accounts.message {
        body = body.push(text(message.clone()).size(12).color(p.text2));
    }
    match &accounts.view {
        None if busy => body = body.push(note("Loading accounts…", p)),
        None => {}
        Some(view) => body = body.push(account_list(view, busy, p, light)),
    }
    body.push(text(ADD_HINT).size(11).color(p.text3)).into()
}

fn account_list(view: &AccountsView, busy: bool, p: Palette, light: bool) -> Column<'_, Msg> {
    let mut list = Column::new().spacing(10);
    if !view.available {
        let reason = view
            .reason
            .clone()
            .unwrap_or_else(|| "Accounts cannot be stored on this computer.".into());
        return list.push(text(reason).size(12).color(p.text2));
    }
    if view.rows.is_empty() {
        list = list.push(text("No saved accounts yet.").size(12).color(p.text2));
    }
    for account in &view.rows {
        list = list.push(account_card(account, busy, p, light));
    }
    if let (Some(email), false) = (&view.live_email, view.live_saved) {
        list = list.push(
            row![
                text(format!("Signed in as {email}"))
                    .size(11)
                    .color(p.text3)
                    .width(Length::Fill),
                button(text("Save current").size(13))
                    .padding(Padding::from([4.0, 11.0]))
                    .style(move |_, status| control(p, status, false))
                    .on_press_maybe((!busy).then_some(Msg::SaveAccount)),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        );
    }
    list
}

fn account_card(account: &AccountRow, busy: bool, p: Palette, light: bool) -> Element<'_, Msg> {
    let dot = container(Space::new())
        .width(Length::Fixed(10.0))
        .height(Length::Fixed(10.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(account_color(&account.color, light))),
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let mut head = row![
        dot,
        column![
            text(account.name.clone()).size(13).color(p.text),
            text(account.email.clone()).size(11).color(p.text3),
        ]
        .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    if account.active {
        head = head.push(text("Current").size(11).color(p.accent));
    } else if !account.enabled {
        head = head.push(text("Off").size(11).color(p.text3));
    }
    let mut card = column![head].spacing(8);
    if account.needs_login {
        card = card.push(
            text("Its login stopped working. Sign in again in the Dawsha app.")
                .size(11)
                .color(p.needs),
        );
    }
    for bar in &account.limits {
        card = card.push(limit_row(bar, p));
    }
    if !account.active {
        card = card.push(actions(account, busy, p));
    }
    container(card)
        .padding(Padding::from([8.0, 10.0]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.surface)),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_CONTROL.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn actions(account: &AccountRow, busy: bool, p: Palette) -> Element<'_, Msg> {
    let switch = account.enabled.then(|| {
        Msg::AskAccount(Confirm {
            op: AccountOp::Switch(account.id.clone()),
            label: account.name.clone(),
        })
    });
    let remove = Msg::AskAccount(Confirm {
        op: AccountOp::Remove(account.id.clone()),
        label: account.name.clone(),
    });
    row![
        Space::new().width(Length::Fill),
        button(text("Switch").size(12))
            .padding(Padding::from([3.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press_maybe(switch.filter(|_| !busy)),
        button(text("Remove").size(12))
            .padding(Padding::from([3.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press_maybe((!busy).then_some(remove)),
    ]
    .spacing(6)
    .into()
}

fn limit_row(bar: &LimitBar, p: Palette) -> Element<'_, Msg> {
    let used = bar.percent.clamp(0.0, 100.0);
    let fill_width = TRACK_WIDTH * (used as f32) / 100.0;
    let fill_color = if used >= FULL_USE {
        p.err
    } else if used >= HIGH_USE {
        p.needs
    } else {
        p.accent
    };
    let fill = container(Space::new())
        .width(Length::Fixed(fill_width))
        .height(Length::Fixed(TRACK_HEIGHT))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill_color)),
            ..container::Style::default()
        });
    let track = container(
        row![
            fill,
            Space::new().width(Length::Fixed(TRACK_WIDTH - fill_width))
        ]
        .height(Length::Fixed(TRACK_HEIGHT)),
    )
    .width(Length::Fixed(TRACK_WIDTH))
    .style(move |_| container::Style {
        background: Some(Background::Color(p.line2)),
        border: Border {
            radius: 2.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    row![
        text(bar.label.clone())
            .size(11)
            .color(p.text2)
            .width(Length::Fixed(56.0)),
        track,
        text(format!("{}%", used.round())).size(11).color(p.text2),
        text(bar.reset.clone())
            .size(11)
            .color(p.text3)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

/// The colour dot for an account's colour name, in the light or dark theme's shade.
fn account_color(name: &str, light: bool) -> Color {
    let hex: u32 = match (name, light) {
        ("violet", false) => 0xb3_9d_ff,
        ("green", false) => 0x5f_dc_9a,
        ("amber", false) => 0xf5_c1_5b,
        ("rose", false) => 0xff_8f_a3,
        ("teal", false) => 0x4f_d8_c8,
        ("slate", false) => 0xa7_b1_c2,
        ("blue", false) => 0x78_b4_ff,
        ("violet", true) => 0x6d_4f_d6,
        ("green", true) => 0x13_80_4f,
        ("amber", true) => 0x9a_5b_00,
        ("rose", true) => 0xc2_3a_55,
        ("teal", true) => 0x0f_7a_70,
        ("slate", true) => 0x5a_65_78,
        (_, true) => 0x25_63_c9,
        (_, false) => 0x78_b4_ff,
    };
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
