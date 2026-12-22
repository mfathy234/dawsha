//! Saved Claude accounts, their usage limits, and switch, remove and save actions.

use crate::accounts_view::{AccountRow, AccountsView, LimitBar};
use crate::agent_accounts::{AccountKind, AgentAccount};
use crate::app::{App, Msg};
use crate::panel::Confirm;
use crate::services::AccountOp;
use crate::theme::Palette;
use crate::ui::{self, BarSize, Ink, Kind, Level, Look, Role, SegStyle, Tone};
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
    menu_open: bool,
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
                accounts.account_menu.as_deref(),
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
    menu_id: Option<&str>,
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
                menu_open: menu_id == Some(account.id.as_str()),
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

pub(super) fn account_preferences(
    preferences: &dawsha_accounts::AccountSettings,
    look: Look,
) -> Element<'static, Msg> {
    use dawsha_accounts::{NearLimit, OpenTabs, PickBy, WindowChoice};
    let near = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Off",
                preferences.near_limit == NearLimit::Off,
                preference_message(preferences, |s| s.near_limit = NearLimit::Off),
            ),
            ui::segment(
                "Suggest",
                preferences.near_limit == NearLimit::Suggest,
                preference_message(preferences, |s| s.near_limit = NearLimit::Suggest),
            ),
            ui::segment(
                "Auto",
                preferences.near_limit == NearLimit::Auto,
                preference_message(preferences, |s| s.near_limit = NearLimit::Auto),
            ),
        ],
    );
    let window = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "5-hour",
                preferences.window == WindowChoice::FiveHour,
                preference_message(preferences, |s| s.window = WindowChoice::FiveHour),
            ),
            ui::segment(
                "Weekly",
                preferences.window == WindowChoice::SevenDay,
                preference_message(preferences, |s| s.window = WindowChoice::SevenDay),
            ),
            ui::segment(
                "Either",
                preferences.window == WindowChoice::Either,
                preference_message(preferences, |s| s.window = WindowChoice::Either),
            ),
        ],
    );
    let pick = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Most room",
                preferences.pick_by == PickBy::Headroom,
                preference_message(preferences, |s| s.pick_by = PickBy::Headroom),
            ),
            ui::segment(
                "List order",
                preferences.pick_by == PickBy::Order,
                preference_message(preferences, |s| s.pick_by = PickBy::Order),
            ),
        ],
    );
    let open_tabs = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Ask",
                preferences.open_tabs == OpenTabs::Ask,
                preference_message(preferences, |s| s.open_tabs = OpenTabs::Ask),
            ),
            ui::segment(
                "Resume them",
                preferences.open_tabs == OpenTabs::Restart,
                preference_message(preferences, |s| s.open_tabs = OpenTabs::Restart),
            ),
            ui::segment(
                "Leave running",
                preferences.open_tabs == OpenTabs::Leave,
                preference_message(preferences, |s| s.open_tabs = OpenTabs::Leave),
            ),
        ],
    );
    let threshold = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        [70.0, 80.0, 90.0, 95.0]
            .into_iter()
            .map(|value| {
                ui::segment(
                    format!("{value:.0}%"),
                    preferences.threshold == value,
                    preference_message(preferences, |s| s.threshold = value),
                )
            })
            .collect(),
    );
    let content = column![
        ui::setting_row(&look, "Near limit", None, near),
        ui::setting_row(&look, "Threshold", None, threshold),
        ui::setting_row(&look, "Watch window", None, window),
        ui::setting_row(&look, "Choose account by", None, pick),
        ui::setting_row(&look, "Open Claude tabs on a switch", None, open_tabs),
        ui::check(
            &look,
            "Show the account switcher on the main screen",
            preferences.show_in_topbar,
            {
                let next = preferences.clone();
                move |on| {
                    let mut next = next.clone();
                    next.show_in_topbar = on;
                    Msg::AccountSettingsChanged(next)
                }
            }
        ),
        ui::check(
            &look,
            "Fetch saved account limits",
            preferences.fetch_limits,
            {
                let next = preferences.clone();
                move |on| {
                    let mut next = next.clone();
                    next.fetch_limits = on;
                    Msg::AccountSettingsChanged(next)
                }
            }
        ),
    ]
    .spacing(ui::tokens::SP2);
    ui::card_headed(&look, "Account switching", vec![], content).into()
}

fn preference_message(
    preferences: &dawsha_accounts::AccountSettings,
    change: impl FnOnce(&mut dawsha_accounts::AccountSettings),
) -> Msg {
    let mut next = preferences.clone();
    change(&mut next);
    Msg::AccountSettingsChanged(next)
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
                .map_or(email.clone(), |plan| format!("{email} Â· {plan}"))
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
        menu_open,
    } = state;
    let mut title = row![ui::tc(
        &look,
        Role::CardTitle,
        Ink::Text,
        account.name.clone()
    )]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    title = title.push(ui::account_drag_handle(
        &look,
        Msg::AccountDragStart(account.id.clone()),
        Msg::AccountDragFinish,
    ));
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
    content = content.push(actions(account, busy, menu_open, look));
    ui::account_drop_target(
        ui::card(&look, content),
        Msg::AccountDragOver(account.id.clone()),
        Msg::AccountDragFinish,
    )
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
        let _label = if account.color == color {
            format!("{} ✓", color.to_ascii_uppercase())
        } else {
            color.to_ascii_uppercase()
        };
        color_buttons.push(ui::account_color(
            &look,
            color,
            account.color == color,
            (!busy).then(|| {
                Msg::AccountAction(AccountOp::Update {
                    id: account.id.clone(),
                    label: None,
                    color: Some(color.to_string()),
                    enabled: None,
                })
            }),
        ));
    }
    let color_row = Row::with_children(color_buttons)
        .spacing(ui::tokens::SP1)
        .wrap();
    let controls = column![
        row![
            ui::btn(&look, Kind::Default, "Rename")
                .on_press(Msg::EditAccountLabel(Some(account.id.clone()))),
            ui::btn(&look, Kind::Default, "Move up")
                .on_press_maybe((!busy && index > 0).then(|| move_action(-1))),
            ui::btn(&look, Kind::Default, "Move down")
                .on_press_maybe((!busy && index + 1 < total).then(|| move_action(1))),
            ui::toggle_maybe(
                &look,
                account.enabled,
                (!busy).then(|| {
                    let id = account.id.clone();
                    Box::new(move |enabled| {
                        Msg::AccountAction(AccountOp::Update {
                            id: id.clone(),
                            label: None,
                            color: None,
                            enabled: Some(enabled),
                        })
                    }) as Box<dyn Fn(bool) -> Msg>
                }),
            ),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        color_row,
    ]
    .spacing(ui::tokens::SP2);
    controls.into()
}

fn actions(account: &AccountRow, busy: bool, menu_open: bool, look: Look) -> Element<'static, Msg> {
    let switch = (account.enabled && !account.active).then(|| {
        Msg::AskAccount(Confirm {
            op: AccountOp::Switch(account.id.clone()),
            label: account.name.clone(),
        })
    });
    let update = account
        .needs_login
        .then(|| Msg::AskAddAccount(Some(account.id.clone())));
    let remove = Msg::AskAccount(Confirm {
        op: AccountOp::Remove(account.id.clone()),
        label: account.name.clone(),
    });
    if menu_open {
        let mut items = Vec::new();
        if let Some(switch) = switch.filter(|_| !busy) {
            items.push(ui::menu_item(
                &look,
                crate::ui::Lead::None,
                format!("Switch to {}", account.name),
                None,
                false,
                Some(switch),
            ));
        }
        if let Some(update) = update.filter(|_| !busy) {
            items.push(ui::menu_item(
                &look,
                crate::ui::Lead::None,
                format!("Update login for {}…", account.name),
                None,
                false,
                Some(update),
            ));
        }
        items.push(ui::menu_item(
            &look,
            crate::ui::Lead::None,
            format!("Remove {}…", account.name),
            None,
            false,
            (!busy).then_some(remove.clone()),
        ));
        return row![
            ui::btn(&look, Kind::Ghost, "More actions").on_press(Msg::AccountMenu(None)),
            ui::menu(&look, 240.0, items),
        ]
        .spacing(ui::tokens::SP2)
        .wrap()
        .into();
    }
    row![
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, "More actions")
            .on_press(Msg::AccountMenu(Some(account.id.clone()))),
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
