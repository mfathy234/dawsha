//! Settings > Accounts: the saved Claude logins and what Dawsha does near a limit and on a switch.

use super::{choice, toggle, Block, Item};
use crate::accounts_view::AccountsView;
use crate::app::{App, Msg};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use crate::view::account_card::{account_card, CardState};
use crate::view::stops::Stops;
use dawsha_accounts::{AccountSettings, NearLimit, OpenTabs, PickBy, WindowChoice};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const FOOTNOTE: &str = "Logins are encrypted with your system keystore and kept in Dawsha\u{2019}s own folder. They never leave this computer, and Dawsha never signs an account out.";

fn pending_notice<'a>(look: &Look, busy: bool, stops: &Stops) -> Element<'a, Msg> {
    column![
        ui::callout(
            look,
            ui::Severity::Info,
            "Waiting for you to sign in. Finish the login in the Claude tab Dawsha opened; it is saved as soon as it completes. If Claude does not ask, type /login there.",
            None,
        ),
        stops.stop(
            look,
            ui::btn(look, Kind::Default, "Cancel")
                .on_press_maybe((!busy).then_some(Msg::CancelAddAccount)),
            (!busy).then_some(Msg::CancelAddAccount),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn empty<'a>(view: &AccountsView, look: &Look, busy: bool, stops: &Stops) -> Element<'a, Msg> {
    let ready = !busy && !view.pending_add;
    let mut actions = Vec::new();
    if let Some(email) = &view.live_email {
        let press = ready.then_some(Msg::SaveAccount);
        let button =
            ui::btn(look, Kind::Primary, format!("Save {email}")).on_press_maybe(press.clone());
        actions.push(stops.stop(look, button, press));
    }
    let (kind, label) = if view.live_email.is_some() {
        (Kind::Default, "Add another account")
    } else {
        (Kind::Primary, "Add account")
    };
    let press = ready.then_some(Msg::AskAddAccount(None));
    let button = ui::btn(look, kind, label)
        .icon(ui::icons::PLUS)
        .on_press_maybe(press.clone());
    actions.push(stops.stop(look, button, press));
    ui::empty(
        look,
        "Switch between Claude accounts",
        "Save each Claude login once, then move between them in a click \u{2014} handy when one account reaches its limit, or to keep work and personal apart.",
        actions,
    )
}

fn saved<'a>(app: &App, look: &Look, stops: &Stops) -> Vec<Block<'a>> {
    let accounts = &app.panel.accounts;
    let mut blocks = Vec::new();
    for error in [&accounts.error, &accounts.watch_error]
        .into_iter()
        .flatten()
    {
        blocks.push(Block::Free(ui::callout(
            look,
            ui::Severity::Error,
            error.clone(),
            None,
        )));
    }
    let Some(view) = &accounts.view else {
        if accounts.busy {
            blocks.push(Block::Free(ui::loading(
                look,
                "Reading your saved accounts…",
            )));
        }
        return blocks;
    };
    if !view.available {
        let reason = view
            .reason
            .clone()
            .unwrap_or_else(|| "Switching accounts is not available here.".into());
        blocks.push(Block::Free(ui::callout(
            look,
            ui::Severity::Warning,
            reason,
            None,
        )));
        return blocks;
    }
    let busy = accounts.busy;
    if view.pending_add {
        blocks.push(Block::Free(pending_notice(look, busy, stops)));
    } else if let (Some(email), false, false) =
        (&view.live_email, view.live_saved, view.rows.is_empty())
    {
        let notice = row![
            ui::t(
                look,
                Role::Secondary,
                format!("Claude Code is signed in as {email}, which is not saved yet.")
            )
            .width(Length::Fill),
            stops.stop(
                look,
                ui::btn(look, Kind::Default, "Save it")
                    .on_press_maybe((!busy).then_some(Msg::SaveAccount)),
                (!busy).then_some(Msg::SaveAccount),
            ),
        ]
        .spacing(ui::tokens::SP3)
        .align_y(iced::Alignment::Center);
        blocks.push(Block::Free(notice.into()));
    }
    if view.rows.is_empty() {
        blocks.push(Block::Free(empty(view, look, busy, stops)));
        return blocks;
    }
    let ready = !busy && !view.pending_add;
    let toolbar = row![
        stops.stop(
            look,
            ui::btn(look, Kind::Primary, "Add account")
                .icon(ui::icons::PLUS)
                .on_press_maybe(ready.then_some(Msg::AskAddAccount(None))),
            ready.then_some(Msg::AskAddAccount(None)),
        ),
        Space::new().width(Length::Fill),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            format!("{} saved \u{b7} drag to reorder", view.rows.len())
        ),
    ]
    .align_y(iced::Alignment::Center);
    blocks.push(Block::Free(toolbar.into()));
    let mut state = CardState {
        busy,
        pending_add: view.pending_add,
        fetch_limits: app.settings.account_settings.fetch_limits,
        editing: accounts.editing_id.as_deref(),
        draft: &accounts.editing_label,
        menu: accounts.account_menu.as_deref(),
        own: None,
    };
    let mut cards = column![].spacing(ui::tokens::SP3);
    for (index, row) in view.rows.iter().enumerate() {
        state.own = crate::view::own_account::card_line(app, &row.id);
        cards = cards.push(account_card(&view.rows, index, &state, *look, stops));
    }
    blocks.push(Block::Free(cards.into()));
    blocks
}

fn changed(preferences: &AccountSettings, change: impl FnOnce(&mut AccountSettings)) -> Msg {
    let mut next = preferences.clone();
    change(&mut next);
    Msg::AccountSettingsChanged(next)
}

/// Which account a new session starts on.
fn starting<'a>(app: &App, look: &Look) -> Item<'a> {
    let s = &app.settings.account_settings;
    let option = |label, ask| {
        let pick = changed(s, |next| next.ask_on_start = ask);
        (label, s.ask_on_start == ask, pick)
    };
    let hint = if s.ask_on_start {
        "Starting one shows your accounts first. The command line, the phone and automations use the main account."
    } else {
        "The main account is the one you switch to. A session can still move to another from its header."
    };
    choice(
        look,
        "New Claude sessions",
        Some(hint.into()),
        vec![
            option("Use the main account", false),
            option("Ask which account", true),
        ],
        true,
    )
    .icon(icons::PLUS)
}

fn preferences<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let s = &app.settings.account_settings;
    let on = s.near_limit != NearLimit::Off;
    let near = |label, value| {
        (
            label,
            s.near_limit == value,
            changed(s, |next| next.near_limit = value),
        )
    };
    let threshold = |label, value: f64| {
        (
            label,
            s.threshold == value,
            changed(s, |next| next.threshold = value),
        )
    };
    let window = |label, value| {
        (
            label,
            s.window == value,
            changed(s, |next| next.window = value),
        )
    };
    let pick = |label, value| {
        (
            label,
            s.pick_by == value,
            changed(s, |next| next.pick_by = value),
        )
    };
    let tabs = |label, value| {
        (
            label,
            s.open_tabs == value,
            changed(s, |next| next.open_tabs = value),
        )
    };
    vec![
        choice(
            look,
            "When an account nears its limit",
            Some(if s.near_limit == NearLimit::Auto {
                "Dawsha moves to another account by itself and tells you, with Undo. With open tabs set to Ask, it suggests instead.".into()
            } else {
                "Suggest shows a notice with a Switch button. Needs at least two saved accounts.".into()
            }),
            vec![
                near("Do nothing", NearLimit::Off),
                near("Suggest", NearLimit::Suggest),
                near("Switch", NearLimit::Auto),
            ],
            true,
        ).icon(icons::CHART),
        choice(
            look,
            "At",
            Some("How much of a limit is used before Dawsha acts.".into()),
            vec![
                threshold("70%", 70.0),
                threshold("80%", 80.0),
                threshold("90%", 90.0),
                threshold("95%", 95.0),
            ],
            on,
        ).icon(icons::CIRCLE_ALERT),
        choice(
            look,
            "Watch",
            Some("The limit window that counts.".into()),
            vec![
                window("5-hour", WindowChoice::FiveHour),
                window("Weekly", WindowChoice::SevenDay),
                window("Either", WindowChoice::Either),
            ],
            on,
        ).icon(icons::EYE),
        choice(
            look,
            "Move to",
            Some("Most room uses each account\u{2019}s last reading.".into()),
            vec![
                pick("Most room left", PickBy::Headroom),
                pick("Next in list", PickBy::Order),
            ],
            on,
        ).icon(icons::SWAP),
        choice(
            look,
            "Open Claude tabs on a switch",
            Some("Resume restarts each tab on the new account.".into()),
            vec![
                tabs("Ask", OpenTabs::Ask),
                tabs("Resume them", OpenTabs::Restart),
                tabs("Leave running", OpenTabs::Leave),
            ],
            true,
        ).icon(icons::TAB_LIST),
        toggle(
            look,
            "Fetch limits for every account",
            Some("Asks Anthropic for each saved account\u{2019}s usage every few minutes, with that account\u{2019}s own login.".into()),
            s.fetch_limits,
            Some(changed(s, |next| next.fetch_limits = !s.fetch_limits)),
        ).icon(icons::REFRESH),
        toggle(
            look,
            "Account switcher on the main screen",
            Some("The active account\u{2019}s name next to Settings. Click it to switch.".into()),
            s.show_in_topbar,
            Some(changed(s, |next| next.show_in_topbar = !s.show_in_topbar)),
        ).icon(icons::PERSON),
    ]
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let stops = Stops::new(app.settings_screen.focus);
    let mut blocks = saved(app, look, &stops);
    // The cards' stops stand before the rows below them.
    blocks.push(Block::Stops(stops.into_presses()));
    if crate::app::own_account::offered(app) {
        blocks.push(Block::Group("New sessions", "", vec![starting(app, look)]));
    }
    blocks.push(Block::Group("Switching", "", preferences(app, look)));
    blocks.push(Block::Free(
        ui::tc(look, Role::Secondary, Ink::Text3, FOOTNOTE).into(),
    ));
    blocks
}
