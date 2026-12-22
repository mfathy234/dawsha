//! Saved Claude accounts, their usage limits, and switch, remove and save actions.

use crate::accounts_view::{AccountRow, AccountsView, LimitBar};
use crate::agent_accounts::{AccountKind, AgentAccount};
use crate::app::{App, Msg};
use crate::panel::Confirm;
use crate::services::AccountOp;
use crate::theme::Palette;
use crate::ui::{self, BarSize, Ink, Kind, Level, Look, Role, Tone};
use iced::widget::{column, container, row, Row, Space};
use iced::{Element, Length};

const HIGH_USE: f64 = 80.0;
const FULL_USE: f64 = 95.0;

struct AccountCardState {
    index: usize,
    total: usize,
    ids: Vec<String>,
    busy: bool,
    editing: bool,
    editing_label: String,
}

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
        Some(view) => {
            body = body.push(account_list(
                view,
                busy,
                accounts.editing_id.as_deref(),
                &accounts.editing_label,
                look,
            ))
        }
    }
    body.into()
}

fn account_list(
    view: &AccountsView,
    busy: bool,
    editing_id: Option<&str>,
    editing_label: &str,
    look: Look,
) -> Element<'static, Msg> {
    let mut list = column![].spacing(ui::tokens::SP3);
    list = list.push(ui::group_header(&look, "Signed in agents", vec![]));
    for (name, identity) in [
        ("Claude Code", &view.agent_accounts.claude),
        ("Codex", &view.agent_accounts.codex),
        ("Antigravity", &view.agent_accounts.agy),
    ] {
        list = list.push(agent_identity(name, identity, look));
    }
    if !view.available {
        let reason = view
            .reason
            .clone()
            .unwrap_or_else(|| "Accounts cannot be stored on this computer.".into());
        return list
            .push(ui::callout(&look, ui::Severity::Warning, reason, None))
            .into();
    }
    list = list.push(ui::group_header(&look, "Saved Claude accounts", vec![]));
    if view.rows.is_empty() {
        list = list.push(ui::empty(
            &look,
            "No saved accounts yet",
            "Save an account in the Dawsha app to see its limits here.",
            vec![],
        ));
    }
    let ids = view
        .rows
        .iter()
        .map(|row| row.id.clone())
        .collect::<Vec<_>>();
    for (index, account) in view.rows.iter().enumerate() {
        list = list.push(account_card(
            account,
            AccountCardState {
                index,
                total: view.rows.len(),
                ids: ids.clone(),
                busy,
                editing: editing_id == Some(account.id.as_str()),
                editing_label: editing_label.to_string(),
            },
            look,
        ));
    }
    if view.pending_add {
        list = list.push(ui::callout(
            &look,
            ui::Severity::Info,
            "Sign in in the new Claude tab. Cancel restores the login that was active before.",
            None,
        ));
        list = list.push(
            ui::btn(&look, Kind::Default, "Cancel sign-in")
                .on_press_maybe((!busy).then_some(Msg::CancelAddAccount)),
        );
    } else {
        list = list.push(
            ui::btn(&look, Kind::Primary, "Add Claude account")
                .on_press_maybe((!busy).then_some(Msg::AskAddAccount(None))),
        );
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

fn agent_identity(
    name: &'static str,
    identity: &AgentAccount,
    look: Look,
) -> Element<'static, Msg> {
    let status = match identity.kind {
        AccountKind::Account => {
            let email = identity.email.clone().unwrap_or_default();
            identity
                .plan
                .as_ref()
                .map_or(email.clone(), |plan| format!("{email} · {plan}"))
        }
        AccountKind::ApiKey => "API key".to_string(),
        AccountKind::None => "Not signed in".to_string(),
    };
    ui::setting_row(&look, name, Some(status), iced::widget::Space::new())
}

fn account_card(
    account: &AccountRow,
    state: AccountCardState,
    look: Look,
) -> Element<'static, Msg> {
    let AccountCardState {
        index,
        total,
        ids,
        busy,
        editing,
        editing_label,
    } = state;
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
    if editing {
        content = content.push(
            ui::field(&look, account.email.clone(), editing_label)
                .label("Account name")
                .on_input(Msg::AccountLabelDraft),
        );
        content = content.push(
            row![
                ui::btn(&look, Kind::Primary, "Save name")
                    .on_press_maybe((!busy).then_some(Msg::SaveAccountLabel)),
                ui::btn(&look, Kind::Ghost, "Cancel").on_press(Msg::EditAccountLabel(None)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
    } else {
        content = content.push(account_controls(account, index, total, ids, busy, look));
    }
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

fn account_controls(
    account: &AccountRow,
    index: usize,
    total: usize,
    ids: Vec<String>,
    busy: bool,
    look: Look,
) -> Element<'static, Msg> {
    let move_action = |delta: isize| {
        let mut ordered = ids.clone();
        let target = index.checked_add_signed(delta).filter(|at| *at < total);
        if let Some(target) = target {
            ordered.swap(index, target);
        }
        Msg::AccountAction(AccountOp::Reorder(ordered))
    };
    let colors = ["blue", "violet", "green", "amber", "rose", "teal", "slate"];
    let mut color_buttons: Vec<Element<'static, Msg>> = Vec::new();
    for color in colors {
        let label = if account.color == color {
            format!("{} ✓", color.to_ascii_uppercase())
        } else {
            color.to_ascii_uppercase()
        };
        color_buttons.push(
            ui::btn(&look, Kind::Ghost, label)
                .on_press_maybe((!busy).then(|| {
                    Msg::AccountAction(AccountOp::Update {
                        id: account.id.clone(),
                        label: None,
                        color: Some(color.to_string()),
                        enabled: None,
                    })
                }))
                .into(),
        );
    }
    let color_row = Row::with_children(color_buttons)
        .spacing(ui::tokens::SP1)
        .wrap();
    let mut controls = column![
        row![
            ui::btn(&look, Kind::Default, "Rename")
                .on_press(Msg::EditAccountLabel(Some(account.id.clone()))),
            ui::btn(&look, Kind::Default, "Move up")
                .on_press_maybe((!busy && index > 0).then(|| move_action(-1))),
            ui::btn(&look, Kind::Default, "Move down")
                .on_press_maybe((!busy && index + 1 < total).then(|| move_action(1))),
            ui::btn(
                &look,
                Kind::Default,
                if account.enabled {
                    "Pause for automatic switching"
                } else {
                    "Include in automatic switching"
                },
            )
            .on_press_maybe((!busy).then(|| {
                Msg::AccountAction(AccountOp::Update {
                    id: account.id.clone(),
                    label: None,
                    color: None,
                    enabled: Some(!account.enabled),
                })
            })),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        color_row,
    ]
    .spacing(ui::tokens::SP2);
    if account.needs_login {
        controls = controls.push(
            ui::btn(&look, Kind::Default, "Update login…")
                .on_press(Msg::AskAddAccount(Some(account.id.clone()))),
        );
    }
    controls.into()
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
