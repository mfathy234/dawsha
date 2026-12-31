//! "Limits by agent", under the top bar's rings: each agent's windows, and under Claude Code its saved accounts
//! with one press to switch, as Dawsha 1's popover has them.

use crate::accounts_view::{AccountRow, AccountsView};
use crate::agent_accounts::{AccountKind, AgentAccount};
use crate::app::{App, Layout, Msg};
use crate::pane::Kind as Agent;
use crate::panel::Confirm;
use crate::services::{now_millis, AccountOp};
use crate::theme::Palette;
use crate::ui::{self, tokens::*, Anchor, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

const WIDTH: f32 = 376.0;
/// How far from the window's end the popover stands, so that it hangs under the rings.
const INSET: f32 = 170.0;
const LABEL: f32 = 70.0;
const PERCENT: f32 = 40.0;
/// An account's disc, as large as the one on the top bar that opens this.
const DISC: f32 = ui::account_pill::AVATAR;

/// Does `message` and closes the popover.
fn then(message: Msg) -> Msg {
    Msg::FromLimits(Box::new(message))
}

/// One window: its name, the battery, the share and when it resets.
struct Window {
    label: String,
    percent: f64,
    reset: String,
}

fn resets_in(resets_at: Option<i64>, now: i64) -> String {
    let Some(at) = resets_at else {
        return String::new();
    };
    let minutes = (at - now) / 60_000;
    match minutes {
        ..=0 => "reset".to_string(),
        1..=59 => format!("resets in {minutes} min"),
        60..=1439 => format!("resets in {} h {} min", minutes / 60, minutes % 60),
        _ => format!("resets in {} d {} h", minutes / 1440, minutes / 60 % 24),
    }
}

/// One agent's block: who it is, how old its reading is and who is signed in.
struct Section<'b> {
    agent: Agent,
    age: String,
    stale: bool,
    account: Option<&'b AgentAccount>,
}

/// "Not signed in", "API key", or the email and plan.
fn account_words(account: &AgentAccount) -> (String, Ink) {
    match account.kind {
        AccountKind::None => ("Not signed in".to_string(), Ink::Text3),
        AccountKind::ApiKey => ("API key".to_string(), Ink::Text2),
        AccountKind::Account => (
            [account.email.clone(), account.plan.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            Ink::Text2,
        ),
    }
}

fn section<'a>(
    app: &App,
    look: &Look,
    what: Section<'_>,
    windows: Vec<Window>,
) -> iced::widget::Column<'a, Msg> {
    let Section {
        agent,
        age,
        stale,
        account,
    } = what;
    let focused = app.panes.get(app.focused).is_some_and(|p| p.kind == agent);
    let age = if windows.is_empty() {
        "no limits reported".to_string()
    } else if stale && !age.is_empty() {
        format!("{age} · stale")
    } else {
        age
    };
    let mut head = row![
        super::home_marks::agent_mark(look, agent, app.settings.theme),
        ui::t(look, Role::CardTitle, agent.label()),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    if focused {
        head = head.push(ui::tc(look, Role::Caption, Ink::Accent, "focused"));
    }
    let head = head.push(Space::new().width(Length::Fill)).push(ui::tc(
        look,
        Role::Caption,
        Ink::Text3,
        age,
    ));
    let mut block = column![head].spacing(SP2);
    if let Some(account) = account {
        let (words, ink) = account_words(account);
        block = block.push(
            container(ui::fill_line(look, Role::Caption, ink, words))
                .padding(Padding::ZERO.left(SP5)),
        );
    }
    let ink = if stale { Ink::Text3 } else { Ink::Text };
    for window in windows {
        block = block.push(
            row![
                container(ui::fit_line(look, Role::Secondary, ink, window.label))
                    .width(Length::Fixed(LABEL)),
                ui::charge(look, window.percent),
                container(ui::tc(
                    look,
                    Role::Secondary,
                    ink,
                    format!("{:.0}%", window.percent)
                ))
                .align_right(Length::Fixed(PERCENT)),
                ui::tc(look, Role::Caption, Ink::Text3, window.reset),
            ]
            .spacing(SP2)
            .align_y(Alignment::Center),
        );
    }
    // The rows of accounts have this room for their hover ground, so the heads and bars keep the same edge.
    block.padding(Padding::from([0.0, SP2]))
}

/// The short reading of one saved account: "5h 62% · Wk 30%".
fn meters(account: &AccountRow) -> String {
    account
        .limits
        .iter()
        .take(2)
        .map(|bar| {
            let name = if bar.label.contains('5') { "5h" } else { "Wk" };
            format!("{name} {:.0}%", bar.percent)
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn account_line<'a>(look: &Look, account: &AccountRow, ready: bool) -> Element<'a, Msg> {
    let sub = if account.needs_login {
        "Sign in again".to_string()
    } else {
        [
            (!account.label.trim().is_empty()).then(|| account.email.clone()),
            account.plan.clone(),
            (!account.enabled).then(|| "paused".to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    };
    let words = column![
        ui::fill_line(look, Role::Body, Ink::Text, account.name.clone()),
        ui::fill_line(
            look,
            Role::Caption,
            if account.needs_login {
                Ink::Danger
            } else {
                Ink::Text3
            },
            sub
        ),
    ]
    .width(Length::Fill);
    let mark: Element<'a, Msg> = if account.active {
        ui::icon_sized(ui::icons::CHECK, ICON_SM, look.accent_ink)
    } else {
        Space::new().width(ICON_SM).into()
    };
    let face = account.face();
    let tint = ui::account_tint(look, &face.color);
    let line = row![
        ui::account_disc(look, face.initials, tint, DISC),
        words,
        ui::tc(look, Role::Caption, Ink::Text2, meters(account)),
        mark
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let switch = (ready && !account.active).then(|| {
        then(Msg::AskAccount(Confirm {
            op: AccountOp::Switch(account.id.clone()),
            label: account.name.clone(),
        }))
    });
    let tip = if account.active {
        format!("{} is active", account.email)
    } else {
        format!("Switch to {}", account.email)
    };
    ui::tip_on(
        look,
        ui::press::press(line)
            .menu_item(look, account.active)
            .width(Length::Fill)
            .padding(Padding::from([SP1, SP2]))
            .on_press_maybe(switch),
        tip,
    )
}

fn switcher<'a>(app: &App, look: &Look, view: &AccountsView) -> Element<'a, Msg> {
    let ready = !app.panel.accounts.busy;
    let ghost = |label: String, message: Msg| {
        ui::btn(look, Kind::Ghost, label)
            .size(Size::Sm)
            .on_press_maybe(ready.then(|| then(message)))
    };
    if view.rows.is_empty() {
        return match view.live_email {
            Some(_) => ghost(
                "Save this login to switch accounts".to_string(),
                Msg::SaveAccount,
            )
            .into(),
            None => Space::new().into(),
        };
    }
    let mut list = column![].spacing(SP_H);
    for account in &view.rows {
        list = list.push(account_line(look, account, ready));
    }
    if view.pending_add {
        list = list.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "Waiting for you to sign in in the Claude tab…",
        ));
    }
    let save = view
        .live_email
        .as_ref()
        .filter(|_| !view.live_saved && !view.pending_add);
    let first: Element<'a, Msg> = match save {
        Some(_) => ghost("Save this login".to_string(), Msg::SaveAccount).into(),
        None => ui::btn(look, Kind::Ghost, "Add account")
            .size(Size::Sm)
            .on_press_maybe((ready && !view.pending_add).then(|| then(Msg::AskAddAccount(None))))
            .into(),
    };
    let manage = ui::btn(look, Kind::Ghost, "Manage…")
        .size(Size::Sm)
        .on_press(then(Msg::ManageAccounts));
    list = list.push(row![first, Space::new().width(Length::Fill), manage]);
    if let Some(email) = save {
        // The whole address, so that it is clear which login is saved.
        list = list.push(
            container(
                ui::tc(look, Role::Caption, Ink::Text3, email.clone())
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            )
            .padding(Padding::from([0.0, SP2])),
        );
    }
    list.into()
}

/// The popover, over everything; a press outside it closes it.
pub(super) fn limits_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let now = now_millis();
    let title = container(ui::t(&look, Role::CardTitle, "Limits by agent"));
    let mut body = column![title.padding(Padding::from([0.0, SP2]))].spacing(SP4);
    let view = app.panel.accounts.view.as_ref().filter(|v| v.available);
    if let Some(view) = view {
        let active = view.rows.iter().find(|row| row.active);
        let bars = active.map_or(&[][..], |row| row.limits.as_slice());
        let resets: Vec<i64> = bars.iter().filter_map(|bar| bar.resets_at).collect();
        let windows = bars
            .iter()
            .map(|bar| Window {
                label: bar.label.clone(),
                percent: bar.percent,
                reset: resets_in(bar.resets_at, now),
            })
            .collect();
        let what = Section {
            agent: Agent::Claude,
            age: active.and_then(|row| row.age.clone()).unwrap_or_default(),
            stale: !resets.is_empty() && resets.iter().all(|at| *at <= now),
            // The saved accounts below already say who is signed in.
            account: view.rows.is_empty().then_some(&view.agent_accounts.claude),
        };
        body = body.push(
            column![
                section(app, &look, what, windows),
                switcher(app, &look, view)
            ]
            .spacing(SP2),
        );
    }
    let known = app.other_limits.known.as_ref();
    let signed = view.map(|view| &view.agent_accounts);
    for (agent, entry, account) in [
        (
            Agent::Codex,
            known.and_then(|k| k.codex.as_ref()),
            signed.map(|a| &a.codex),
        ),
        (
            Agent::Antigravity,
            known.and_then(|k| k.agy.as_ref()),
            signed.map(|a| &a.agy),
        ),
    ] {
        let focused = app.panes.get(app.focused).is_some_and(|p| p.kind == agent);
        let signed_in = account.is_some_and(|a| a.kind != AccountKind::None);
        if entry.is_none() && !signed_in && !focused {
            continue;
        }
        let windows = entry.map_or_else(Vec::new, |entry| {
            entry
                .windows
                .iter()
                .map(|w| Window {
                    label: w.label.clone(),
                    percent: w.percent,
                    reset: resets_in(w.resets_at, now),
                })
                .collect()
        });
        let age = entry.map_or_else(String::new, |entry| {
            match (now - entry.at).max(0) / 60_000 {
                0 => "updated just now".to_string(),
                minutes => format!("updated {minutes} min ago"),
            }
        });
        let what = Section {
            agent,
            age,
            stale: entry.is_some_and(|entry| crate::home_limits::is_stale(entry, now)),
            account,
        };
        body = body.push(section(app, &look, what, windows));
    }
    let usage = ui::btn(&look, Kind::Ghost, "Open Usage")
        .size(Size::Sm)
        .on_press(then(Msg::SetLayout(Layout::Usage)));
    body = body.push(row![Space::new().width(Length::Fill), usage]);
    let card = container(ui::scroll_fit(
        &look,
        container(body).padding(Padding::from([SP3, SP4])),
        app.window.height - 80.0,
    ))
    .width(Length::Fixed(WIDTH));
    ui::popup_layer(
        ui::menu(&look, WIDTH, vec![card.into()]),
        if app.limits_at_foot {
            Anchor::BottomStart(app.sidebar_width())
        } else {
            Anchor::TopEnd(INSET + app.caption_room())
        },
        Msg::ToggleLimits,
    )
}
