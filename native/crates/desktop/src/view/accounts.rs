//! Saved Claude accounts and the signed-in agents, as the side panel lists them.

use super::account_card::{account_card, CardState};
use super::stops::Stops;
use crate::accounts_view::AccountsView;
use crate::agent_accounts::{AccountKind, AgentAccount};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::column;
use iced::Element;

const FOOTNOTE: &str = "Logins are encrypted with your system keystore and kept in Dawsha\u{2019}s own folder. They never leave this computer, and Dawsha never signs an account out.";

pub(super) fn accounts_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let accounts = &app.panel.accounts;
    let busy = accounts.busy;
    let mut body = column![].spacing(ui::tokens::SP3);
    for error in [&accounts.error, &accounts.watch_error]
        .into_iter()
        .flatten()
    {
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
            let state = CardState {
                busy,
                pending_add: view.pending_add,
                fetch_limits: app.settings.account_settings.fetch_limits,
                editing: accounts.editing_id.as_deref(),
                draft: &accounts.editing_label,
                menu: accounts.account_menu.as_deref(),
            };
            body = body.push(account_list(view, &state, look));
        }
    }
    body.into()
}

fn account_list(view: &AccountsView, state: &CardState<'_>, look: Look) -> Element<'static, Msg> {
    let mut list = column![].spacing(ui::tokens::SP3);
    list = list.push(ui::group_header(&look, "Signed in agents", vec![]));
    let mut agents = column![];
    for (name, identity) in [
        ("Claude Code", &view.agent_accounts.claude),
        ("Codex", &view.agent_accounts.codex),
        ("Antigravity", &view.agent_accounts.agy),
    ] {
        agents = agents.push(agent_identity(name, identity, look));
    }
    list = list.push(agents);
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
            "Switch between Claude accounts",
            "Save each Claude login once, then move between them in a click \u{2014} handy when one account reaches its limit, or to keep work and personal apart.",
            vec![],
        ));
    }
    for index in 0..view.rows.len() {
        list = list.push(account_card(
            &view.rows,
            index,
            state,
            look,
            &Stops::new(None),
        ));
    }
    list = list.push(add_control(view.pending_add, state.busy, look));
    if !view.rows.is_empty() {
        let saved = format!("{} saved \u{b7} drag to reorder", view.rows.len());
        list = list.push(ui::tc(&look, Role::Caption, Ink::Text3, saved));
    }
    if let (Some(email), false) = (&view.live_email, view.live_saved) {
        list = list.push(ui::setting_row(
            &look,
            format!("Signed in as {email}"),
            None,
            ui::btn(&look, Kind::Default, "Save current")
                .on_press_maybe((!state.busy).then_some(Msg::SaveAccount)),
        ));
    }
    list.push(ui::tc(&look, Role::Caption, Ink::Text3, FOOTNOTE))
        .into()
}

fn add_control(pending: bool, busy: bool, look: Look) -> Element<'static, Msg> {
    if !pending {
        return ui::btn(&look, Kind::Primary, "Add Claude account")
            .on_press_maybe((!busy).then_some(Msg::AskAddAccount(None)))
            .into();
    }
    column![
        ui::callout(
            &look,
            ui::Severity::Info,
            "Sign in in the new Claude tab. Cancel restores the login that was active before.",
            None,
        ),
        ui::btn(&look, Kind::Default, "Cancel sign-in")
            .on_press_maybe((!busy).then_some(Msg::CancelAddAccount)),
    ]
    .spacing(ui::tokens::SP3)
    .into()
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
    ui::list_row(&look, name).light().secondary(status).into()
}
