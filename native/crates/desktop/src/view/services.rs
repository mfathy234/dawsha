//! The Services screen: one header, the Run commands panel under it, the chosen page and the log pane.

use super::services_containers::{containers, environments};
use super::services_logs::logs;
use super::services_perf::{performance, performance_tools};
use super::services_ports::ports;
use super::services_runs::run_panel;
use super::services_table::overview;
use crate::app::services_view_ui::project_list;
use crate::app::{App, Msg};
use crate::services_ui::{Ask, Msg as ServicesMsg, Page};
use crate::services_view::ViewMsg;
use crate::theme::Palette;
use crate::ui::{self, icons, Choice, Ink, Kind, Look, Role, SegStyle, Severity, Size as Height};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, stack, Space};
use iced::{Element, Length};

/// Dawsha 1 hides the title below this width.
const TITLE_FROM: f32 = 900.0;
const PROJECT_WIDTH: f32 = 158.0;
const PROJECT_LEAST: f32 = 104.0;
/// The window's bar above the page.
const TOP_BAR: f32 = 47.0;

pub(super) fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

pub(super) fn view_act(message: ViewMsg) -> Msg {
    Msg::Services(ServicesMsg::View(message))
}

/// A sentence in place of a page's content.
pub(super) fn note<'a>(look: &Look, text: impl Into<String>) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Body, Ink::Text2, text.into()))
        .padding([ui::tokens::SP5, ui::tokens::SP4])
        .width(Length::Fill)
        .into()
}

/// The Services screen, with the confirmation and the last result layered over it.
pub(super) fn services_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.services;
    let body: Element<'_, Msg> = if state.page == Page::Databases {
        super::db::databases_view(app, p)
    } else {
        responsive(move |size| page_body(app, look, size)).into()
    };
    let page = column![header(app, look), ui::seam(&look), body]
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![page];
    if let Some((text, failed)) = &state.notice {
        let severity = if *failed {
            Severity::Error
        } else {
            Severity::Info
        };
        let toast = ui::toast(
            &look,
            severity,
            text.clone(),
            Vec::new(),
            view_act(ViewMsg::DismissNotice),
        );
        layers = layers.push(
            container(toast)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(Vertical::Bottom)
                .padding(ui::tokens::SP4),
        );
    }
    if let Some(ask) = &state.ask {
        layers = layers.push(ask_dialog(ask, &look));
    }
    layers.into()
}

fn page_body(app: &App, look: Look, size: iced::Size) -> Element<'_, Msg> {
    let mut page = column![].width(Length::Fill).height(Length::Fill);
    if app.services.view.runs_open && app.services.page != Page::Performance {
        page = page.push(run_panel(app, look, run_height(app, size.height)));
    }
    let body: Element<'_, Msg> = match app.services.page {
        Page::Overview => split(app, look, overview(app, look, size.width)),
        Page::Containers => split(app, look, containers(app, look)),
        Page::Logs => logs(app, look),
        Page::Environments => environments(app, look),
        Page::Ports => ports(app, look),
        Page::Performance => performance(app, look),
        Page::Databases => Space::new().into(),
    };
    page.push(body).into()
}

/// The least height Dawsha 1 keeps for the table under the Run commands panel.
const TABLE_LEAST: f32 = 210.0;
/// The least height of the Run commands panel.
const RUNS_LEAST: f32 = 180.0;

/// How tall the Run commands panel may be: 58 % of the page, less when the table and the logs need the room.
fn run_height(app: &App, height: f32) -> f32 {
    let logs = match app.services.page {
        Page::Overview | Page::Containers => logs_height(app),
        _ => 0.0,
    };
    (height - logs - TABLE_LEAST)
        .max(RUNS_LEAST)
        .min(height * 0.58)
}

/// How much of the page the log pane under a table takes: 34 % of the window, header included.
fn logs_height(app: &App) -> f32 {
    let window = app.window;
    let least = if window.width <= 850.0 { 260.0 } else { 176.0 };
    ((window.height - TOP_BAR) * 0.34).max(least)
}

/// The page over the log pane: the logs take 34 % of the page, header included.
fn split<'a>(app: &'a App, look: Look, top: Element<'a, Msg>) -> Element<'a, Msg> {
    let below = logs_height(app);
    column![
        container(top)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true),
        container(logs(app, look)).height(Length::Fixed(below)),
    ]
    .height(Length::Fill)
    .into()
}

fn page_name(page: Page) -> Option<&'static str> {
    crate::services_ui::PAGES
        .iter()
        .find(|(candidate, _)| *candidate == page)
        .map(|(_, name)| *name)
        .filter(|_| !matches!(page, Page::Performance | Page::Databases))
}

/// The page switch: two pages of their own and a third that names the chosen one of the others.
fn tabs(app: &App, look: Look) -> Element<'_, Msg> {
    let page = app.services.page;
    let other = page_name(page);
    let tab = |label: &str, icon, target| {
        ui::segment(label, page == target, act(ServicesMsg::Page(target))).lead(icon)
    };
    let switch = ui::segmented(
        &look,
        SegStyle::Accent,
        false,
        vec![
            tab("Performance", icons::CHART, Page::Performance),
            tab("Databases", icons::DATABASE, Page::Databases),
            ui::segment(
                other.unwrap_or("More"),
                other.is_some(),
                act(ServicesMsg::ToggleMore),
            )
            .trail(icons::CHEVRON_DOWN),
        ],
    );
    let menu = app.services.more_open.then(|| {
        let items = crate::services_ui::PAGES
            .iter()
            .filter(|(target, _)| page_name(*target).is_some())
            .map(|&(target, name)| {
                ui::menu_item(
                    &look,
                    ui::Lead::None,
                    name,
                    None,
                    page == target,
                    Some(act(ServicesMsg::Page(target))),
                )
            })
            .collect();
        ui::menu(&look, 180.0, items)
    });
    ui::popover::anchored(switch, menu, act(ServicesMsg::ToggleMore))
}

/// How wide a small button with an icon is.
pub(super) fn button_width(label: &str) -> f32 {
    ui::text_width(label, Role::Label, None) + 2.0 * ui::tokens::SP3 + 14.0 + ui::tokens::SP2
}

fn project_tools(app: &App, look: Look, room: f32) -> (f32, Element<'_, Msg>) {
    let buttons: f32 = ["Add project", "Refresh", "Run commands"]
        .iter()
        .map(|label| button_width(label) + ui::tokens::SP2)
        .sum();
    // The picker gives way first, so the buttons stay inside a narrow window.
    let picker_width = (room - buttons).clamp(PROJECT_LEAST, PROJECT_WIDTH);
    let projects = project_list(app);
    let has = !projects.is_empty();
    let room = picker_width - 48.0;
    let choices: Vec<Choice> = if has {
        projects
            .iter()
            .map(|(folder, name)| {
                Choice::new(folder.clone(), ui::fit_width(name, room, Role::Body, None))
            })
            .collect()
    } else {
        vec![Choice::new("", "No projects")]
    };
    let shown = app.services.folder.as_deref().unwrap_or_default();
    let selected = projects
        .iter()
        .find(|(folder, _)| crate::recent::same(folder, shown))
        .map_or("", |(folder, _)| folder.as_str());
    let mut choices = choices;
    if has && selected.is_empty() {
        choices.insert(0, Choice::new("", "Choose a project"));
    }
    let picker = ui::select_field(&look, choices, selected, picker_width, |folder| {
        view_act(ViewMsg::PickProject(folder))
    });
    let tool = |label: &'static str, icon, message: Option<Msg>| {
        ui::btn(&look, Kind::Default, label)
            .size(Height::Sm)
            .icon(icon)
            .on_press_maybe(message)
    };
    let width = picker_width + buttons;
    let tools = row![
        picker,
        tool(
            "Add project",
            icons::PLUS,
            Some(view_act(ViewMsg::AddProject))
        ),
        tool("Refresh", icons::REFRESH, Some(act(ServicesMsg::Refresh))),
        tool(
            "Run commands",
            icons::PLAY,
            has.then(|| view_act(ViewMsg::ToggleRuns))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    (width, tools.into())
}

fn database_tools(app: &App, look: Look) -> (f32, Element<'_, Msg>) {
    use crate::app::db::DbMsg;
    let mut tools = row![].spacing(ui::tokens::SP2).align_y(Vertical::Center);
    let mut width = 0.0;
    let tool = |label: &'static str, icon| {
        ui::btn(&look, Kind::Default, label)
            .size(Height::Sm)
            .icon(icon)
    };
    if !app.db.selected.is_empty() && app.db.engine() != "mongodb" {
        width += button_width("New query") + ui::tokens::SP2;
        tools =
            tools.push(tool("New query", icons::PLUS).on_press(Msg::Databases(DbMsg::NewQuery)));
    }
    if !app.db.connections.is_empty() {
        width += button_width("Open beside the terminals") + ui::tokens::SP2;
        tools = tools.push(tool("Open beside the terminals", icons::LAYOUT).on_press(
            Msg::Databases(DbMsg::Beside(crate::app::db::BesideMsg::Open)),
        ));
    }
    width += button_width("New connection");
    tools = tools.push(
        tool("New connection", icons::PLUS).on_press_maybe(
            app.db
                .load_error
                .is_none()
                .then_some(Msg::Databases(DbMsg::OpenForm)),
        ),
    );
    if !app.db.selected.is_empty() {
        width += button_width("Ask agent") + ui::tokens::SP2;
        tools = tools.push(ui::tip_on(
            &look,
            ui::btn(&look, Kind::Default, "Ask agent")
                .size(Height::Sm)
                .on_press_maybe(
                    crate::app::db::ask_table(app).map(|_| Msg::Databases(DbMsg::AskAgent)),
                ),
            "Add this table and its columns to a session prompt".to_owned(),
        ));
    }
    (width, tools.into())
}

/// One line when everything fits, else the title and pages over the page's own tools.
fn header(app: &App, look: Look) -> Element<'_, Msg> {
    let line = responsive(move |size| header_at(app, look, size.width)).height(Length::Shrink);
    let chrome = look.p.chrome;
    ui::card::region(chrome, line)
        .padding([10.0, ui::tokens::SP4])
        .width(Length::Fill)
        .into()
}

fn header_at(app: &App, look: Look, width: f32) -> Element<'_, Msg> {
    let (tools_width, tools) = match app.services.page {
        Page::Performance => performance_tools(app, look),
        Page::Databases => database_tools(app, look),
        _ => project_tools(app, look, width),
    };
    let mut head = row![].spacing(ui::tokens::SP2).align_y(Vertical::Center);
    let mut used = 0.0;
    // The width the responsive measures is inside the bar's own padding.
    if width + 2.0 * ui::tokens::SP4 > TITLE_FROM {
        head = head
            .push(ui::t(&look, Role::PageTitle, "Services"))
            .push(Space::new().width(ui::tokens::SP1));
        used += ui::text_width("Services", Role::PageTitle, None) + 3.0 * ui::tokens::SP2;
    }
    let other = page_name(app.services.page).unwrap_or("More");
    used += ["Performance", "Databases", other]
        .iter()
        .map(|label| ui::text_width(label, Role::Label, None) + 28.0 + 14.0 + 4.0)
        .sum::<f32>()
        + 8.0;
    head = head.push(tabs(app, look));
    if used + ui::tokens::SP4 + tools_width <= width {
        return head
            .push(Space::new().width(Length::Fill))
            .push(tools)
            .into();
    }
    column![head, row![Space::new().width(Length::Fill), tools]]
        .spacing(ui::tokens::SP2)
        .into()
}

/// The confirmation dialog for freeing a port, removing a command, or updating packages.
pub(super) fn ask_dialog<'a>(ask: &Ask, look: &Look) -> Element<'a, Msg> {
    let (title, body, confirm, destructive) = match ask {
        Ask::StopPort {
            title,
            body,
            confirm,
            ..
        }
        | Ask::RemoveLocal {
            title,
            body,
            confirm,
            ..
        } => (title.clone(), body.clone(), confirm.clone(), true),
        Ask::UpdatePackages {
            title,
            body,
            confirm,
            ..
        } => (title.clone(), body.clone(), confirm.clone(), false),
    };
    let confirm_kind = if destructive {
        Kind::Danger
    } else {
        Kind::Primary
    };
    let content = ui::dialog_frame(
        look,
        title,
        ui::t(look, Role::Body, body).into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(act(ServicesMsg::Cancel))
                .into(),
            ui::btn(look, confirm_kind, confirm)
                .on_press(act(ServicesMsg::Confirm))
                .into(),
        ],
    );
    ui::modal(
        look,
        Space::new().width(Length::Fill).height(Length::Fill),
        content,
        act(ServicesMsg::Cancel),
    )
}
