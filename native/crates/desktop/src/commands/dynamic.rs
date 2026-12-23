//! The commands made from what is open: one per session and project, the Claude accounts, and the
//! other agents a chat can move to.

use super::Command;
use crate::accounts_view::AccountRow;
use crate::app::layouts::LayoutMsg;
use crate::app::sidebar::{self, SidebarMsg};
use crate::app::tabs::TabsMsg;
use crate::app::turns::TurnMsg;
use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::panel::{Confirm, PanelTab};
use crate::services::AccountOp;

const AGENTS: [(Kind, &str, &str, usize); 3] = [
    (Kind::Claude, "claude", "Claude", 1),
    (Kind::Codex, "codex", "Codex", 2),
    (Kind::Antigravity, "agy", "Antigravity", 3),
];

fn entry(id: String, title: String, group: &'static str, run: Msg) -> Command {
    Command {
        id,
        title,
        group,
        keywords: None,
        hint: None,
        mark: None,
        search_only: false,
        keys: Vec::new(),
        scope_grid: false,
        run: vec![run],
    }
}

fn sessions(app: &App) -> Vec<Command> {
    let projects = sidebar::projects(app);
    sidebar::sessions(app)
        .into_iter()
        .map(|session| {
            let mut command = entry(
                format!("session:{}", session.id),
                format!("{} · {}", session.pane + 1, session.title),
                "Sessions",
                Msg::Sidebar(SidebarMsg::Open(session.id)),
            );
            command.hint = projects
                .iter()
                .find(|p| p.id == session.project)
                .map(|p| p.name.clone());
            command.mark = app.panes.get(session.pane).map(|p| p.kind);
            command
        })
        .collect()
}

fn projects(app: &App) -> Vec<Command> {
    sidebar::projects(app)
        .into_iter()
        .filter(|project| !project.id.is_empty())
        .flat_map(|project| {
            AGENTS.map(|(kind, id, name, launcher)| {
                let mut command = entry(
                    format!("project:{}:{id}", project.id),
                    format!("Start {name} in {}", project.name),
                    "Projects",
                    Msg::Sidebar(SidebarMsg::Start(project.id.clone(), launcher)),
                );
                command.mark = Some(kind);
                command.keywords =
                    (kind == Kind::Antigravity).then(|| "agy antigravity gemini".to_string());
                command.search_only = kind != Kind::Claude;
                command
            })
        })
        .collect()
}

fn presets(app: &App) -> Vec<Command> {
    app.settings
        .presets
        .iter()
        .map(|preset| {
            let start = crate::app::presets::PresetMsg::Start(preset.id.clone());
            let mut command = entry(
                format!("preset:{}", preset.id),
                format!("Start preset: {}", preset.name),
                "Projects",
                Msg::Preset(start),
            );
            command.mark = Some(preset.agent).filter(|kind| *kind != Kind::Shell);
            command
        })
        .collect()
}

fn accounts(app: &App) -> Vec<Command> {
    let Some(view) = app.panel.accounts.view.as_ref().filter(|v| v.available) else {
        return Vec::new();
    };
    let mut commands: Vec<Command> = view
        .rows
        .iter()
        .filter(|row| !row.active)
        .map(|row| {
            let ask = Msg::AskAccount(Confirm {
                op: AccountOp::Switch(row.id.clone()),
                label: row.name.clone(),
            });
            let mut command = entry(
                format!("account:{}", row.id),
                format!("Switch Claude account to {}", row.name),
                "Actions",
                ask,
            );
            command.hint = (row.name != row.email).then(|| row.email.clone());
            command.mark = Some(Kind::Claude);
            command.search_only = true;
            command.keywords = Some(format!(
                "claude account login switch {} {}",
                row.email, row.name
            ));
            command
        })
        .collect();
    if let Some(row) = next_account(app, &view.rows) {
        let ask = Msg::AskAccount(Confirm {
            op: AccountOp::Switch(row.id.clone()),
            label: row.name.clone(),
        });
        let mut next = entry(
            "account.next".into(),
            "Switch to the next Claude account".into(),
            "Actions",
            ask,
        );
        next.hint = Some(row.name.clone());
        next.keywords = Some("claude account rotate next login".into());
        next.search_only = true;
        commands.push(next);
    }
    let mut add = entry(
        "account.add".into(),
        "Add a Claude account".into(),
        "Actions",
        Msg::AskAddAccount(None),
    );
    add.keywords = Some("claude account login sign in save".into());
    add.search_only = true;
    commands.push(add);
    let mut manage = entry(
        "account.manage".into(),
        "Manage Claude accounts".into(),
        "Actions",
        Msg::Sidebar(SidebarMsg::ShowPanel(PanelTab::Accounts)),
    );
    manage.keywords = Some("claude accounts settings switch login".into());
    manage.search_only = true;
    commands.push(manage);
    commands
}

/// The saved account rotation would move to: one with room left, by the order the setting picks.
fn next_account<'a>(app: &App, rows: &'a [AccountRow]) -> Option<&'a AccountRow> {
    let settings = &app.settings.account_settings;
    let now = crate::services::now_millis();
    let used = |row: &AccountRow| {
        row.limits
            .iter()
            .filter(|bar| bar.resets_at.is_none_or(|at| at > now))
            .fold(0.0_f64, |used, bar| used.max(bar.percent))
    };
    let mut free = rows
        .iter()
        .filter(|row| row.enabled && !row.needs_login && !row.active)
        .filter(|row| used(row) < settings.threshold);
    match settings.pick_by {
        dawsha_accounts::PickBy::Headroom => free.min_by(|a, b| used(a).total_cmp(&used(b))),
        dawsha_accounts::PickBy::Order => free.next(),
    }
}

/// In the chat: move it to another agent's session.
fn chat_switches(app: &App) -> Vec<Command> {
    if !app.chat_shown() {
        return Vec::new();
    }
    let active_kind = app.chat.active_kind();
    AGENTS
        .iter()
        .filter(|(kind, ..)| Some(*kind) != active_kind)
        .filter_map(|&(kind, id, name, _)| {
            let pane = app.panes.iter().find(|p| p.kind == kind && !p.ended())?;
            let mut command = entry(
                format!("relay.switch:{id}"),
                format!("Switch to {name}"),
                "Actions",
                Msg::ChatSwitch(pane.snapshot.session),
            );
            command.keywords = Some("relay chat agent switch active baton".into());
            command.mark = Some(kind);
            Some(command)
        })
        .collect()
}

/// Every command of this kind, in the Electron app's order.
fn turn_checks(app: &App) -> Vec<Command> {
    sidebar::projects(app)
        .into_iter()
        .filter(|project| !project.id.is_empty())
        .map(|project| {
            entry(
                format!("turnChecks:{}", project.id),
                format!("Checks after each reply in {}", project.name),
                "Projects",
                Msg::Turn(TurnMsg::ChecksPick(project.id)),
            )
        })
        .collect()
}

fn saved_layouts(app: &App) -> Vec<Command> {
    app.settings
        .layouts
        .iter()
        .map(|layout| {
            let id = crate::layouts::id(layout);
            let mut command = entry(
                format!("layout:{id}"),
                format!("Open \"{}\"", crate::layouts::name(layout)),
                "Layouts",
                Msg::Layouts(LayoutMsg::Open(id.to_string())),
            );
            command.keywords = Some("layout workspace".into());
            command.hint = (app.cli_on_path == Some(true)).then(|| {
                format!(
                    "{} open {}",
                    crate::cli_path::COMMAND,
                    crate::layouts::slug(crate::layouts::name(layout))
                )
            });
            command
        })
        .collect()
}

/// Browsing shows this many closed sessions; the rest are found by typing.
const CLOSED_BROWSE: usize = 8;

fn closed(app: &App) -> Vec<Command> {
    let projects = sidebar::projects(app);
    let now = crate::app::care::now_millis();
    crate::app::tabs::closed_sessions(app)
        .into_iter()
        .enumerate()
        .map(|(at, kept)| {
            let press = TabsMsg::Resume(kept.agent.clone(), kept.session.clone());
            let mut command = entry(
                format!("closed:{}:{}", kept.agent, kept.session),
                kept.title.clone(),
                "Closed sessions",
                Msg::Tabs(press),
            );
            command.hint = projects
                .iter()
                .find(|p| p.id == kept.project)
                .map(|p| format!("{} · {}", p.name, ago(now - kept.closed_at)));
            command.mark = match kept.agent.as_str() {
                "claude" => Some(Kind::Claude),
                "codex" => Some(Kind::Codex),
                "agy" => Some(Kind::Antigravity),
                _ => None,
            };
            command.search_only = at >= CLOSED_BROWSE;
            command
        })
        .collect()
}

/// Electron's `closedAgoShort`.
fn ago(millis: i64) -> String {
    match millis.max(0) / 60_000 {
        0 => "now".into(),
        m @ 1..=59 => format!("{m}m"),
        m @ 60..=1439 => format!("{}h", m / 60),
        m => match m / 1440 {
            d @ 0..=6 => format!("{d}d"),
            d @ 7..=364 => format!("{}w", d / 7),
            d => format!("{}y", d / 365),
        },
    }
}

pub(super) fn commands(app: &App) -> Vec<Command> {
    let mut commands = sessions(app);
    commands.extend(closed(app));
    commands.extend(projects(app));
    commands.extend(presets(app));
    commands.extend(accounts(app));
    commands.extend(chat_switches(app));
    commands.extend(turn_checks(app));
    commands.extend(saved_layouts(app));
    commands
}
