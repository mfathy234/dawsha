//! The session's panel, beside the one session of the Side panel layout or docked beside the grid.

use super::send;
use crate::app::notebook_links as links;
use crate::app::sessions::SessionsMsg;
use crate::app::{App, Layout, Msg, PaneGitStatus};
use crate::pane::Pane;
use crate::panel::InChatMsg;
use crate::sessions_prefs::SideTab;
use crate::theme::Palette;
use crate::todo_truth::Mark;
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length};

fn icon_of(tab: SideTab) -> icons::Icon {
    match tab {
        SideTab::Changes => icons::DIFF,
        SideTab::Plan => icons::TAB_LIST,
        SideTab::Checks => icons::CIRCLE_CHECK,
        SideTab::InChat => icons::INVENTORY,
        SideTab::Notes => icons::NAV_NOTES,
        SideTab::Http => icons::NAV_HTTP,
        SideTab::Work => icons::RELAY,
    }
}

/// The panel, `width` wide: the card with its resize edge, or the folded rail.
pub(in crate::view) fn panel<'a>(app: &'a App, p: Palette, width: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let docked = app.layout != Layout::Panel;
    if !docked && !app.side_shown(app.sessions_room()) {
        let show = ui::icon_btn(
            &look,
            icons::CHEVRON_LEFT,
            "Show the session panel",
            IconSize::Md,
            false,
            Some(send(SessionsMsg::PanelOpen(true))),
        );
        let rail = container(show).center_x(Length::Fill).padding(4);
        return container(ui::sessions::plain_card(&look, rail))
            .width(Length::Fixed(width))
            .height(Length::Fill)
            .into();
    }
    let run = app.orch_run_here();
    let orchestrated = run.is_some() || app.settings.orchestrator.enabled;
    let tab = app.side_tab();
    let close = ui::icon_btn(
        &look,
        icons::CLOSE,
        "Close the session panel",
        IconSize::Sm,
        false,
        Some(if docked {
            Msg::TogglePanel
        } else {
            send(SessionsMsg::PanelOpen(false))
        }),
    );
    let mut head = row![
        ui::line(
            &look,
            Role::SectionTitle,
            Ink::Text,
            if tab == SideTab::Notes {
                SideTab::InChat.label()
            } else {
                tab.label()
            },
        ),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    if !docked {
        let grid = ui::btn(&look, Kind::Ghost, "Back to grid")
            .size(ui::Size::Sm)
            .on_press(Msg::SetLayout(Layout::Grid));
        head = head.push(grid);
    }
    let head = head.push(close);
    let tabs = ui::panel_tabs(
        &look,
        tabs_of(orchestrated)
            .into_iter()
            .map(|each| ui::PanelTabItem {
                icon: icon_of(each),
                label: each.short(),
                selected: each == tab,
                count: count_of(app, each),
                on_press: tab_press(app, each),
            })
            .collect(),
    );
    let body = match (app.panes.get(app.focused), tab) {
        (None, _) => ui::empty_line(&look, "No session is open."),
        (Some(pane), SideTab::Changes) => super::changes::changes(app, pane, &look),
        (Some(pane), SideTab::Plan) => plan(app, pane, &look),
        (Some(pane), SideTab::Checks) => super::checks::checks(app, pane, &look),
        (Some(_), SideTab::Notes) => crate::view::notebook::tab_body(app, p),
        (Some(_), SideTab::InChat) => crate::view::in_chat::in_chat_body(app, p, width),
        (Some(pane), SideTab::Http) => super::http::calls(app, pane, &look),
        (Some(_), SideTab::Work) => match run {
            Some(run) => crate::view::orch::tab_body(app, p, run),
            None => crate::view::orch::no_run(app, &look),
        },
    };
    let edge = edge(
        &look,
        app.window.height - app.top_height() - 2.0 * crate::theme::GAP,
    );
    row![
        edge,
        ui::sessions::side_card(&look, head.into(), tabs, body)
    ]
    .width(Length::Fixed(width + crate::theme::GAP))
    .height(Length::Fill)
    .into()
}

/// The edge that widens or narrows the panel when dragged; two presses bring the first width back.
pub(in crate::view) fn edge<'a>(look: &Look, height: f32) -> Element<'a, Msg> {
    use crate::app::dock_resize::DockMsg;
    let dock = |message| send(SessionsMsg::Dock(message));
    container(ui::gutter::grip(
        look,
        iced::Vector::new(crate::theme::GAP, height.max(1.0)),
        dock(DockMsg::Start),
        move |delta| dock(DockMsg::Drag(delta)),
        dock(DockMsg::End),
        dock(DockMsg::Reset),
    ))
    .width(Length::Fixed(crate::theme::GAP))
    .height(Length::Fill)
    .into()
}

/// What a press on a tab does: Notes opens the facts while this session's suggestions wait, which its number counts.
fn tab_press(app: &App, tab: SideTab) -> Msg {
    let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    match session.filter(|_| tab == SideTab::Notes) {
        Some(session) if crate::app::knowledge_started::waiting(app, session) > 0 => {
            Msg::Sidebar(crate::app::sidebar::SidebarMsg::PaneFacts(session.0))
        }
        _ => send(SessionsMsg::Tab(tab)),
    }
}

/// The small number beside a tab's icon.
fn count_of(app: &App, tab: SideTab) -> String {
    let Some(pane) = app.panes.get(app.focused) else {
        return String::new();
    };
    let session = pane.snapshot.session;
    match tab {
        SideTab::Changes => match status(app, pane) {
            Some(PaneGitStatus::Ready(status)) if !status.info.files.is_empty() => {
                status.info.files.len().to_string()
            }
            _ => String::new(),
        },
        SideTab::Plan => app
            .todo_plans
            .get(&session)
            .filter(|steps| !steps.is_empty())
            .map_or_else(String::new, |steps| {
                let done = steps
                    .iter()
                    .filter(|step| step.status == "completed")
                    .count();
                format!("{done}/{}", steps.len())
            }),
        SideTab::Checks if super::checks::running(app, session) => "…".to_owned(),
        SideTab::Work => app.orch_run_here().map_or_else(String::new, |run| {
            let (done, all) = run.progress();
            format!("{done}/{all}")
        }),
        SideTab::Notes => match app
            .settings
            .home_todos
            .iter()
            .filter(|item| !item.done && links::links_pane(app, item, app.focused))
            .count()
            + crate::app::knowledge_started::waiting(app, session)
        {
            0 => String::new(),
            n => n.to_string(),
        },
        SideTab::Http => match super::http::waiting(app, session) {
            0 => String::new(),
            n => n.to_string(),
        },
        _ => String::new(),
    }
}

/// The git status of the pane's folder, as the header reads it.
pub(super) fn status<'a>(app: &'a App, pane: &Pane) -> Option<&'a PaneGitStatus> {
    let launch = pane.launch.as_ref()?;
    app.pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd))
}

/// A tab with nothing to show yet, and what will fill it.
pub(super) fn nothing<'a>(
    look: &Look,
    title: &'static str,
    hint: &'static str,
) -> Element<'a, Msg> {
    column![
        ui::tc(look, Role::Body, Ink::Text, title),
        ui::tc(look, Role::Secondary, Ink::Text3, hint),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

/// The link to the session's written plan, when it has one.
fn plan_link<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let plan = app.panel.session.plan_file.as_ref()?;
    let open = Msg::InChat(InChatMsg::OpenPlan);
    let button = ui::btn(look, Kind::Ghost, "Open plan")
        .size(ui::Size::Sm)
        .on_press(open.clone());
    Some(
        ui::list_row(look, plan.title.clone())
            .lead(ui::Lead::Element(ui::file_mark(look, &plan.path)))
            .trailing(button)
            .on_press(open)
            .into(),
    )
}

fn plan<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Element<'a, Msg> {
    let steps = steps(app, pane, look);
    match plan_link(app, look) {
        Some(link) => column![link, steps].spacing(ui::tokens::SP3).into(),
        None => steps,
    }
}

fn steps<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Element<'a, Msg> {
    let Some(steps) = app
        .todo_plans
        .get(&pane.snapshot.session)
        .filter(|steps| !steps.is_empty())
    else {
        // A written plan is linked above: only the to-do list is missing then.
        let title = match app.panel.session.plan_file {
            Some(_) => "No to-do list yet.",
            None => "No plan yet.",
        };
        return nothing(
            look,
            title,
            "When the agent writes a to-do list, it shows up here.",
        );
    };
    let done = steps.iter().filter(|s| s.status == "completed").count();
    let head = if done < steps.len() {
        format!("{done} of {} done", steps.len())
    } else {
        format!("All {} done", steps.len())
    };
    let mut list = Column::new().spacing(ui::tokens::SP2).push(ui::tc(
        look,
        Role::Secondary,
        Ink::Text3,
        head,
    ));
    let folded = crate::panel::folded_steps(steps.iter().map(|step| step.status.as_str()));
    let open = app.panel.session.ui.done_steps;
    if folded > 0 {
        list = list.push(crate::view::in_chat::finished_steps(look, folded, open));
    }
    let state = Some(crate::app::sidebar::pane_state(pane));
    for step in steps
        .iter()
        .filter(|step| folded == 0 || open || step.status != "completed")
    {
        let (mark, ink, words) = match crate::todo_truth::mark(&step.status, state) {
            Mark::Done => (Some(icons::CHECK), Ink::Text3, &step.label),
            Mark::Turning => (None, Ink::Text, step.active.as_ref().unwrap_or(&step.label)),
            Mark::Paused => (Some(icons::CIRCLE_HALF), Ink::Text, &step.label),
            Mark::Open => (Some(icons::MINUS), Ink::Text2, &step.label),
        };
        let mark = match mark {
            Some(icon) => ui::icon_ink(look, icon, ui::tokens::ICON_SM, ink),
            None => ui::spinner::spinner(look),
        };
        list = list.push(
            row![
                mark,
                ui::tc(look, Role::Body, ink, words.clone()).width(Length::Fill),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    list.into()
}

/// The tabs shown: the Work tab joins them while the Orchestrator is on, or a run is here.
fn tabs_of(orchestrated: bool) -> Vec<SideTab> {
    let mut tabs = SideTab::ALL.to_vec();
    if orchestrated {
        tabs.insert(2, SideTab::Work);
    }
    tabs
}
