//! The top bar's popup menus and the status toast.

use crate::app::page_bar::PagesMsg;
use crate::app::{App, Msg, LAUNCHERS};
use crate::pane::Kind as Agent;
use crate::theme::{mark, Palette};
use crate::ui::tokens::{SP1, SP4};
use crate::ui::{self, icons, Anchor, Kind, Lead, Look, Role, Severity, Size};
use crate::view::sessions::view_items;
use iced::widget::responsive;
use iced::Element;

/// The View menu of the Sessions layouts: the side panel and the Mini window.
pub(in crate::view) fn view_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    responsive(move |size| {
        ui::popup_layer(
            ui::menu(&look, crate::view::sessions::WIDTH, view_items(app, &look)),
            if app.settings.appearance.framed() {
                Anchor::At(app.sidebar_width() + SP4, crate::theme::FRAME_BAR - SP1)
            } else {
                Anchor::TopEnd(super::plan::plan(app, size.width).view_menu_end(app))
            },
            Msg::ToggleViewMenu,
        )
    })
    .into()
}

/// The logo's menu.
pub(in crate::view) fn more_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut items = vec![ui::menu_item(
        &look,
        Lead::Icon(icons::CHART),
        "Usage",
        None,
        false,
        Some(Msg::SetLayout(crate::app::Layout::Usage)),
    )];
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::PANEL_RIGHT),
        "Session panel",
        None,
        app.panel.open,
        Some(Msg::TogglePanel),
    ));
    items.extend(view_items(app, &look));
    items.push(ui::menu_separator(&look));
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::INFO),
        "Take the tour",
        None,
        false,
        Some(Msg::StartUi(crate::app::start_flow::StartMsg::Tour(
            crate::app::start_tour::TourMsg::Start,
        ))),
    ));
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::CLOSE),
        "Quit Dawsha",
        None,
        false,
        Some(Msg::Quit),
    ));
    ui::popup_layer(
        ui::menu(&look, crate::view::sessions::WIDTH, items),
        Anchor::TopStart(SP4),
        Msg::ToggleMore,
    )
}

/// The most room the main account's name takes beside Claude Code.
const ACCOUNT: f32 = 120.0;

/// The New session menu: every agent and the shell, resume, the folder and the worktree option.
pub(in crate::view) fn new_session_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let theme = app.settings.theme;
    let linked = app.link.is_some();
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    let mut items: Vec<Element<'_, Msg>> = vec![
        ui::menu_group(&look, "Folder"),
        ui::menu_item(
            &look,
            app.settings
                .folder
                .as_deref()
                .map_or(Lead::Icon(icons::FOLDER), |folder| {
                    super::super::sidebar::folder_lead(app, folder)
                }),
            folder,
            Some("Change".into()),
            false,
            Some(Msg::ToggleFolders),
        ),
        ui::menu_separator(&look),
        ui::menu_group(&look, "Start"),
    ];
    // Where a press starts it, once there is more than one account to be on.
    let main = crate::app::own_account::offered(app)
        .then(|| crate::view::own_account::main_name(app))
        .flatten()
        .map(|name| ui::fit_width(&name, ACCOUNT, Role::Caption, None));
    for (i, (kind, _, _)) in LAUNCHERS.iter().enumerate() {
        let lead = if *kind == Agent::Shell {
            Lead::Icon(icons::TERMINAL)
        } else {
            let (letter, bg, fg) = mark(*kind, theme);
            Lead::Element(ui::mark(&look, letter, bg, fg, ui::tokens::ICON_XL))
        };
        items.push(ui::menu_item(
            &look,
            lead,
            kind.label(),
            main.clone().filter(|_| *kind == Agent::Claude),
            app.new_other == Some(i),
            linked.then_some(Msg::Start(i)),
        ));
    }
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::DATABASE),
        "Database beside the terminals",
        None,
        app.db_beside.is_some(),
        Some(Msg::Databases(crate::app::DbMsg::Beside(
            crate::app::BesideMsg::Open,
        ))),
    ));
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::HISTORY),
        "Resume a session",
        None,
        false,
        linked.then_some(Msg::ToggleResume),
    ));
    if app.settings.more.relay_in_menu {
        items.push(ui::menu_item(
            &look,
            Lead::Icon(icons::RELAY),
            "New chat…",
            Some("Ctrl+Shift+M".into()),
            false,
            linked.then_some(Msg::StartUi(crate::app::start_flow::StartMsg::Chat(
                crate::app::start_chat::ChatMsg::Open,
            ))),
        ));
    }
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::COMPARE),
        "Ask two agents…",
        Some("Ctrl+Shift+A".into()),
        false,
        linked.then_some(Msg::Compare(crate::app::compare::CompareMsg::Open)),
    ));
    if app
        .panes
        .get(app.focused)
        .is_some_and(|pane| pane.kind == Agent::Shell)
    {
        items.push(ui::menu_item(
            &look,
            Lead::Icon(icons::HISTORY),
            "Project shell history",
            None,
            false,
            Some(Msg::ToggleShellHistory),
        ));
    }
    items.push(ui::menu_separator(&look));
    items.extend(crate::view::presets::menu_items(app, &look));
    items.push(ui::menu_separator(&look));
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::BRANCH),
        "In a new worktree",
        None,
        app.worktree_launch,
        Some(Msg::ToggleWorktreeLaunch),
    ));
    ui::popup_layer(
        ui::menu(&look, 280.0, items),
        crate::view::menus::new_anchor(app),
        Msg::ToggleNew,
    )
}

/// The quiet line after a hidden page was opened from More.
fn keep_offer<'a>(look: &Look, page: crate::page_bar::Page) -> Element<'a, Msg> {
    let keep = ui::btn(look, Kind::Ghost, "Keep in the bar")
        .size(Size::Sm)
        .on_press(Msg::Pages(PagesMsg::Set(page, false)));
    ui::toast(
        look,
        Severity::Info,
        format!("{} is under More.", page.label()),
        vec![keep.into()],
        Msg::Pages(PagesMsg::DismissOffer),
    )
}

/// The status note as a toast: an error the user should see, with its actions.
pub(in crate::view) fn status_toast(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    let failed_setup = app.setup_runs.iter().find(|run| run.failed);
    if app.status.is_empty() && failed_setup.is_none() {
        return app.pages_bar.offer.map(|page| keep_offer(&look, page));
    }
    let mut actions: Vec<Element<'_, Msg>> = Vec::new();
    let message = if let Some(run) = failed_setup {
        actions.push(
            ui::btn(&look, Kind::Ghost, "Retry")
                .size(Size::Sm)
                .on_press(Msg::RetryWorktreeSetup(run.cwd.clone()))
                .into(),
        );
        actions.push(
            ui::btn(&look, Kind::Ghost, "Start anyway")
                .size(Size::Sm)
                .on_press(Msg::StartAnywayWorktreeSetup(run.cwd.clone()))
                .into(),
        );
        "The worktree setup failed; the agent did not start.".to_string()
    } else {
        app.status.clone()
    };
    let severity = if failed_setup.is_some() {
        Severity::Error
    } else {
        tone(&message)
    };
    Some(ui::toast(
        &look,
        severity,
        message,
        actions,
        Msg::DismissStatus,
    ))
}

/// How a status reads: something that was done is not shown as an error, and something only partly
/// done is a warning. Everything else stays an error.
pub(in crate::view) fn tone(message: &str) -> Severity {
    if message == crate::app::orchestrator::ASKS_YOU {
        return Severity::Warning;
    }
    const DONE: [&str; 13] = [
        "Copied",
        "Opened ",
        "Sent ",
        "Added ",
        "Starting ",
        "Removed ",
        "Closed ",
        "Recording title saved",
        "Recording paused",
        "Recording resumed",
        "Dawsha will merge ",
        "The queue has finished",
        crate::app::orchestrator::PLAN_READY,
    ];
    let done = DONE.iter().any(|start| message.starts_with(start))
        || message.ends_with(" is back.")
        || message.ends_with(" are back.")
        || message.contains(" snoozed: ");
    if !done {
        Severity::Error
    } else if message.contains("Not opened:") || message.contains(", but ") {
        Severity::Warning
    } else {
        Severity::Info
    }
}
