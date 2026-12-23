//! One saved account's card: who it is, how used it is, and what can be done with it.

use super::stops::Stops;
use crate::accounts_view::{AccountRow, LimitBar};
use crate::app::{account_name_id, Msg};
use crate::panel::Confirm;
use crate::services::AccountOp;
use crate::ui::{self, BarSize, IconSize, Ink, Kind, Level, Look, Role, Tone};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const HIGH_USE: f64 = 80.0;
const FULL_USE: f64 = 95.0;
const MENU_WIDTH: f32 = 220.0;
const DOT: f32 = 8.0;
const COLORS: [(&str, &str); 7] = [
    ("blue", "Blue"),
    ("violet", "Violet"),
    ("green", "Green"),
    ("amber", "Amber"),
    ("rose", "Rose"),
    ("teal", "Teal"),
    ("slate", "Slate"),
];

/// What every card needs to know about the tab around it.
pub(super) struct CardState<'a> {
    pub busy: bool,
    pub pending_add: bool,
    pub fetch_limits: bool,
    pub editing: Option<&'a str>,
    pub draft: &'a str,
    pub menu: Option<&'a str>,
}

pub(super) fn account_card(
    rows: &[AccountRow],
    index: usize,
    state: &CardState<'_>,
    look: Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let Some(account) = rows.get(index) else {
        return Space::new().into();
    };
    let mut content = column![head(account, state, look, stops)].spacing(ui::tokens::SP2);
    if let Some(detail) = detail(account) {
        content = content.push(ui::fit_line(&look, Role::Secondary, Ink::Text2, detail));
    }
    for limit in &account.limits {
        content = content.push(limit_row(limit, look));
    }
    let age = match &account.age {
        Some(age) => age.clone(),
        None if state.fetch_limits => "Fetching limits…".into(),
        None => "Limits show once this account has been active".into(),
    };
    let age = ui::tc(&look, Role::Caption, Ink::Text3, age);
    // With no button to show, the menu shares the line of the last reading.
    if account.needs_login || !account.active {
        content = content.push(age);
        content = content.push(actions(rows, index, state, look, stops));
    } else {
        content = content.push(
            row![
                container(age).width(Length::Fill),
                more(rows, index, state, look, stops)
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        );
    }
    ui::account_drop_target(
        ui::card(&look, content),
        Msg::AccountDragOver(account.id.clone()),
        Msg::AccountDragFinish,
    )
}

fn detail(account: &AccountRow) -> Option<String> {
    let email = (!account.label.trim().is_empty()).then_some(account.email.as_str());
    let parts: Vec<&str> = [
        email,
        account.plan.as_deref(),
        account.organization.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn head(
    account: &AccountRow,
    state: &CardState<'_>,
    look: Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let name: Element<'static, Msg> = if state.editing == Some(account.id.as_str()) {
        ui::on_escape(
            ui::field(&look, account.email.clone(), state.draft.to_string())
                .id(account_name_id())
                .compact()
                .on_input(Msg::AccountLabelDraft)
                .on_submit(Msg::SaveAccountLabel),
            Msg::EditAccountLabel(None),
        )
    } else {
        ui::fit_line(&look, Role::CardTitle, Ink::Text, account.name.clone())
    };
    let mut head = row![
        ui::account_drag_handle(
            &look,
            Msg::AccountDragStart(account.id.clone()),
            Msg::AccountDragFinish,
        ),
        ui::swatch(ui::account_tint(&look, &account.color), DOT, DOT, DOT / 2.0),
        container(name).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if account.active {
        head = head.push(ui::chip(&look, Tone::Accent, "Active"));
    } else if !account.enabled {
        head = head.push(ui::chip(&look, Tone::Muted, "Paused"));
    }
    let flip = (!state.busy).then(|| {
        Msg::AccountAction(AccountOp::Update {
            id: account.id.clone(),
            label: None,
            color: None,
            enabled: Some(!account.enabled),
        })
    });
    head.push(stops.stop(&look, enable_switch(account, state.busy, look), flip))
        .into()
}

fn enable_switch(account: &AccountRow, busy: bool, look: Look) -> Element<'static, Msg> {
    let id = account.id.clone();
    let switch = ui::toggle_maybe(
        &look,
        account.enabled,
        (!busy).then(|| {
            Box::new(move |enabled| {
                Msg::AccountAction(AccountOp::Update {
                    id: id.clone(),
                    label: None,
                    color: None,
                    enabled: Some(enabled),
                })
            }) as Box<dyn Fn(bool) -> Msg>
        }),
    );
    let tip = if account.enabled {
        "Included in automatic switching"
    } else {
        "Paused: never suggested or picked near a limit"
    };
    ui::tip_on(&look, switch, tip)
}

/// Update login when it is needed, Switch when another account is in use, and the menu.
fn actions(
    rows: &[AccountRow],
    index: usize,
    state: &CardState<'_>,
    look: Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let Some(account) = rows.get(index) else {
        return Space::new().into();
    };
    let ready = !state.busy && !state.pending_add;
    let mut actions = row![Space::new().width(Length::Fill)]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if account.needs_login {
        let press = ready.then(|| Msg::AskAddAccount(Some(account.id.clone())));
        let update = ui::btn(&look, Kind::Default, "Update login…")
            .size(ui::Size::Sm)
            .on_press_maybe(press.clone());
        actions = actions.push(ui::tip_on(
            &look,
            stops.stop(&look, update, press),
            "The saved login stopped working. Sign in again to keep using this account.",
        ));
    }
    if !account.active {
        let switch = Msg::AskAccount(Confirm {
            op: AccountOp::Switch(account.id.clone()),
            label: account.name.clone(),
        });
        let press = ready.then_some(switch);
        let button = ui::btn(&look, Kind::Default, "Switch")
            .size(ui::Size::Sm)
            .on_press_maybe(press.clone());
        actions = actions.push(stops.stop(&look, button, press));
    }
    actions.push(more(rows, index, state, look, stops)).into()
}

/// The "…" button with its menu.
fn more(
    rows: &[AccountRow],
    index: usize,
    state: &CardState<'_>,
    look: Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let Some(account) = rows.get(index) else {
        return Space::new().into();
    };
    let open = state.menu == Some(account.id.as_str());
    let more = ui::icon_btn(
        &look,
        ui::icons::MORE,
        "More actions",
        IconSize::Sm,
        open,
        Some(Msg::AccountMenu((!open).then(|| account.id.clone()))),
    );
    let toggle = Msg::AccountMenu((!open).then(|| account.id.clone()));
    let more = stops.stop(&look, more, Some(toggle));
    let menu = open.then(|| card_menu(rows, index, state.busy, look, stops));
    ui::anchored(more, menu, Msg::AccountMenu(None))
}

fn card_menu(
    rows: &[AccountRow],
    index: usize,
    busy: bool,
    look: Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let Some(account) = rows.get(index) else {
        return Space::new().into();
    };
    let item = |label: &str, message: Option<Msg>| {
        let row = ui::menu_item(&look, ui::Lead::None, label, None, false, message.clone());
        stops.stop(&look, row, message)
    };
    let id = account.id.clone();
    let mut items = vec![
        item("Rename", Some(Msg::EditAccountLabel(Some(id.clone())))),
        ui::menu_group(&look, "Colour"),
    ];
    for (color, name) in COLORS {
        let paint = Msg::AccountAction(AccountOp::Update {
            id: id.clone(),
            label: None,
            color: Some(color.to_string()),
            enabled: None,
        });
        let choice = (!busy).then_some(paint);
        let row = ui::menu_item(
            &look,
            ui::Lead::Element(ui::swatch(
                ui::account_tint(&look, color),
                DOT,
                DOT,
                DOT / 2.0,
            )),
            name,
            None,
            account.color == color,
            choice.clone(),
        );
        items.push(stops.stop(&look, row, choice));
    }
    let moved = |target: Option<usize>| {
        let target = target.filter(|at| *at < rows.len() && !busy)?;
        let mut ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
        ids.swap(index, target);
        Some(Msg::AccountAction(AccountOp::Reorder(ids)))
    };
    let remove = Msg::AskAccount(Confirm {
        op: AccountOp::Remove(id.clone()),
        label: account.name.clone(),
    });
    items.extend([
        ui::menu_separator(&look),
        item("Move up", moved(index.checked_sub(1))),
        item("Move down", moved(index.checked_add(1))),
        item(
            "Update login…",
            (!busy).then_some(Msg::AskAddAccount(Some(id))),
        ),
        ui::menu_separator(&look),
        item("Remove…", (!busy).then_some(remove)),
    ]);
    ui::menu(&look, MENU_WIDTH, items)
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

#[cfg(test)]
mod layout_tests {
    use crate::accounts_view::{AccountRow, AccountsView, LimitBar};
    use crate::app::App;
    use crate::settings::Settings;

    fn row(name: &str, active: bool, needs_login: bool) -> AccountRow {
        AccountRow {
            id: name.into(),
            name: name.into(),
            label: name.into(),
            email: "a.very.long.address.for.one.person@a-long-company-name.example.test".into(),
            plan: Some("Max 20x".into()),
            organization: Some("مؤسسة الاختبار للتقنية".into()),
            age: needs_login.then(|| "as of 3h ago".into()),
            color: "violet".into(),
            active,
            enabled: active || needs_login,
            needs_login,
            limits: vec![LimitBar {
                label: "Weekly".into(),
                percent: 100.0,
                reset: "Resets in 47h 59m".into(),
                resets_at: None,
            }],
        }
    }

    #[test]
    fn a_filled_account_card_fits_the_side_panel_and_wider() {
        let long = "An account name that goes on and on well past any card";
        let rows = vec![
            row(long, true, false),
            row("حساب العمل", false, true),
            row("Personal", false, false),
        ];
        let mut found = Vec::new();
        for editing in [None, Some("Personal")] {
            let mut app = App::new(None, String::new(), Settings::default());
            app.panel.accounts.view = Some(AccountsView {
                available: true,
                rows: rows.clone(),
                ..AccountsView::default()
            });
            app.panel.accounts.editing_id = editing.map(str::to_string);
            for width in [280.0, 320.0, 420.0, 600.0] {
                let look = crate::theme::palette_of(&app.settings);
                let element = crate::view::accounts::accounts_body(&app, look);
                for problem in crate::view::layout_check::problems(element, width, f32::INFINITY) {
                    found.push(format!("{editing:?} at {width}: {problem}"));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
