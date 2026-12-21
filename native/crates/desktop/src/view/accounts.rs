//! Saved Claude accounts, their usage limits, and switch, remove and save actions.

use crate::accounts_view::{AccountRow, AccountsView, LimitBar};
use crate::app::{App, Msg};
use crate::panel::Confirm;
use crate::services::AccountOp;
use crate::theme::Palette;
use crate::ui::{self, BarSize, Ink, Kind, Level, Look, Role, Tone};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const HIGH_USE: f64 = 80.0;
const FULL_USE: f64 = 95.0;
const ADD_HINT: &str = "Add an account in the Dawsha app for now.";

pub(super) fn accounts_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let accounts = &app.panel.accounts;
    let busy = accounts.busy;
    let mut body = column![].spacing(ui::tokens::SP3);
    if let Some(error) = &accounts.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if let Some(message) = &accounts.message {
        body = body.push(ui::callout(
            &look,
            ui::Severity::Info,
            message.clone(),
            None,
        ));
    }
    match &accounts.view {
        None if busy => body = body.push(ui::loading(&look, "Loading accounts…")),
        None => {}
        Some(view) => body = body.push(account_list(view, busy, look)),
    }
    body.push(ui::t(&look, Role::Caption, ADD_HINT)).into()
}

fn account_list(view: &AccountsView, busy: bool, look: Look) -> Element<'static, Msg> {
    if !view.available {
        let reason = view
            .reason
            .clone()
            .unwrap_or_else(|| "Accounts cannot be stored on this computer.".into());
        return ui::callout(&look, ui::Severity::Warning, reason, None);
    }
    let mut list = column![].spacing(ui::tokens::SP3);
    if view.rows.is_empty() {
        list = list.push(ui::empty(
            &look,
            "No saved accounts yet",
            "Save an account in the Dawsha app to see its limits here.",
            vec![],
        ));
    }
    for account in &view.rows {
        list = list.push(account_card(account, busy, look));
    }
    if let (Some(email), false) = (&view.live_email, view.live_saved) {
        list = list.push(ui::setting_row(
            &look,
            format!("Signed in as {email}"),
            None,
            ui::btn(&look, Kind::Default, "Save current")
                .on_press_maybe((!busy).then_some(Msg::SaveAccount)),
        ));
    }
    list.into()
}

fn account_card(account: &AccountRow, busy: bool, look: Look) -> Element<'static, Msg> {
    let mut title = row![ui::tc(
        &look,
        Role::CardTitle,
        Ink::Text,
        account.name.clone()
    )]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if account.active {
        title = title.push(ui::chip(&look, Tone::Accent, "Current"));
    } else if !account.enabled {
        title = title.push(ui::chip(&look, Tone::Muted, "Off"));
    }
    let mut content = column![title, ui::t(&look, Role::Secondary, account.email.clone())]
        .spacing(ui::tokens::SP2);
    if account.needs_login {
        content = content.push(ui::callout(
            &look,
            ui::Severity::Warning,
            "Its login stopped working. Sign in again in the Dawsha app.",
            None,
        ));
    }
    for limit in &account.limits {
        content = content.push(limit_row(limit, look));
    }
    if !account.active {
        content = content.push(actions(account, busy, look));
    }
    ui::card(&look, content).into()
}

fn actions(account: &AccountRow, busy: bool, look: Look) -> Element<'static, Msg> {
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
        ui::btn(&look, Kind::Default, "Switch").on_press_maybe(switch.filter(|_| !busy)),
        ui::btn(
            &look,
            Kind::DangerQuiet,
            format!("Remove {}…", account.name)
        )
        .on_press_maybe((!busy).then_some(remove)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

fn limit_row(bar: &LimitBar, look: Look) -> Element<'static, Msg> {
    let used = bar.percent.clamp(0.0, 100.0);
    let level = if used >= FULL_USE {
        Level::Full
    } else if used >= HIGH_USE {
        Level::High
    } else {
        Level::Normal
    };
    row![
        ui::t(&look, Role::Secondary, bar.label.clone()).width(Length::Fixed(64.0)),
        container(ui::bar(
            &look,
            Some((used / 100.0) as f32),
            BarSize::Sm,
            level,
            false
        ))
        .width(Length::Fill),
        ui::t(&look, Role::MonoSm, format!("{}%", used.round())),
        ui::t(&look, Role::Caption, bar.reset.clone()),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .into()
}
