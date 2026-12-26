//! The single top bar: the logo, the views, the Sessions layouts, utilities and New session.
//! Built only from the design system (`crate::ui`).

mod framed;
pub(in crate::view) mod limits;
mod menus;
mod plan;

pub(super) use framed::{frame_bar, rings_room};
pub(super) use menus::{more_menu, new_session_menu, status_toast, tone, view_menu};

use crate::app::clips::{ClipsMsg, NotesMsg};
use crate::app::{App, Layout, Msg};
use crate::theme::Palette;
use crate::ui::nav::NavEntry;
use crate::ui::tokens::{SP1, SP2};
use crate::ui::{self, frame_icons, icons, IconSize, Kind, Look, Role, Size};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::alignment::Vertical;
use iced::widget::{container, responsive, row};
use iced::{Element, Length, Padding};
use plan::{plan, Plan};

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    crate::app::sessions::is_sessions(layout)
}

const VIEWS: [(&str, Layout, icons::Icon); 13] = [
    ("Home", Layout::Home, icons::NAV_HOME),
    ("Board", Layout::TeamBoard, icons::NAV_BRIEF),
    ("Sessions", Layout::Grid, icons::TERMINAL),
    ("Notes", Layout::Notes, icons::NAV_NOTES),
    ("Missions", Layout::Missions, icons::NAV_MISSIONS),
    ("Files", Layout::Files, icons::FOLDER),
    ("Work", Layout::Delivery, icons::NAV_WORK),
    ("Skills", Layout::Skills, icons::NAV_SKILLS),
    ("MCP", Layout::Mcp, icons::TOOL_MCP),
    ("HTTP", Layout::Http, icons::NAV_HTTP),
    ("Tools", Layout::Tools, icons::NAV_TOOLS),
    ("Services", Layout::Services, icons::LAYOUT),
    ("What is slow", Layout::Slow, icons::CLOCK),
];

/// The Sessions layouts: word, layout, icon and tooltip.
const LAYOUTS: [(&str, Layout, icons::Icon, &str); 3] = [
    (
        "Grid",
        Layout::Grid,
        frame_icons::LAYOUT_GRID,
        "Show sessions as a grid",
    ),
    (
        "Board",
        Layout::Board,
        frame_icons::LAYOUT_BOARD,
        "Show sessions as a board (Ctrl+Shift+B)",
    ),
    (
        "Side panel",
        Layout::Panel,
        icons::PANEL_RIGHT,
        "Show one session with its changes, plan and checks beside it",
    ),
];

/// Whether `layout` is the view a top-bar entry stands for.
fn is_current(app: &App, layout: Layout) -> bool {
    if layout == Layout::Grid {
        is_sessions(app.layout)
    } else if layout == Layout::Services {
        matches!(app.layout, Layout::Services | Layout::Databases)
    } else {
        app.layout == layout
    }
}

/// The active account's name, when Settings show it on the main screen.
pub(super) fn account_name(app: &App) -> Option<String> {
    limits::face(app).map(|face| face.name)
}

pub(super) fn top_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    responsive(move |size| bar_at(app, p, size.width))
        // Without this the bar takes a share of the window's height instead of its own.
        .height(Length::Shrink)
        .into()
}

fn context<'a>(app: &'a App, look: &Look, plan: &Plan) -> Element<'a, Msg> {
    let entries = LAYOUTS
        .iter()
        .map(|&(label, layout, icon, tip)| {
            let entry = NavEntry {
                label,
                icon,
                current: match layout {
                    Layout::Grid => {
                        matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Chat)
                    }
                    other => app.layout == other,
                },
                on_press: Msg::SetLayout(layout),
                count: 0,
            };
            (entry, tip)
        })
        .collect();
    let switch = ui::nav::layout_switch(look, entries);
    let mut group = row![switch].spacing(SP1).align_y(Vertical::Center);
    if plan.view_button {
        group = group.push(if plan.view_word {
            ui::btn(look, Kind::Ghost, "View")
                .size(Size::Sm)
                .trailing(icons::CHEVRON_DOWN)
                .on_press(Msg::ToggleViewMenu)
                .into()
        } else {
            ui::icon_btn(
                look,
                icons::CHEVRON_DOWN,
                "View",
                IconSize::Md,
                app.show_view_menu,
                Some(Msg::ToggleViewMenu),
            )
        });
    }
    group.into()
}

/// The views, as the top bar and the Sidebar frame list them.
pub(in crate::view) fn entries(app: &App) -> Vec<NavEntry<Msg>> {
    VIEWS
        .iter()
        .map(|&(label, layout, icon)| NavEntry {
            label,
            icon,
            current: !app.show_settings && is_current(app, layout),
            on_press: if layout == Layout::Grid {
                Msg::Sessions(crate::app::sessions::SessionsMsg::Open)
            } else if layout == Layout::Skills && app.layout == Layout::Skills {
                Msg::SetLayout(Layout::Grid)
            } else {
                Msg::SetLayout(layout)
            },
            // Suggested facts wait on the Notes page.
            count: match layout {
                Layout::Notes => app.knowledge.waiting,
                _ => 0,
            },
        })
        .collect()
}

fn bar_at(app: &App, p: Palette, width: f32) -> Element<'_, Msg> {
    let look = Look::new(p);
    let plan = plan(app, width);
    let entries = entries(app);
    let views = ui::nav::nav(&look, entries, plan.icons);
    let mut middle = row![].spacing(SP2).align_y(Vertical::Center);
    let mut any = false;
    if app.waiting > 0 {
        let verb = if app.waiting == 1 { "needs" } else { "need" };
        middle = middle.push(
            ui::btn(&look, Kind::Default, format!("{} {verb} you", app.waiting))
                .size(Size::Sm)
                .on_press(Msg::PetPressed),
        );
        any = true;
    }
    if show_pill(&app.update) {
        let action = match app.update.status {
            UpdateStatus::Available => Some(Msg::ShowUpdateOffer),
            UpdateStatus::Ready | UpdateStatus::Error => Some(Msg::UpdatePressed),
            _ => None,
        };
        middle = middle.push(match plan.update {
            plan::Update::Icon => ui::icon_btn(
                &look,
                icons::DOWNLOAD,
                plan::UPDATE_SHORT,
                IconSize::Lg,
                false,
                action,
            ),
            words => {
                let label = if words == plan::Update::Short {
                    plan::UPDATE_SHORT.to_string()
                } else {
                    pill_label(&app.update)
                };
                ui::btn(&look, Kind::Default, label)
                    .size(Size::Sm)
                    .on_press_maybe(action)
                    .into()
            }
        });
        any = true;
    }
    let mut utilities: Vec<Element<'_, Msg>> = Vec::new();
    if is_sessions(app.layout) && !app.show_settings {
        let line = container(ui::seam_v(&look)).height(ui::tokens::ICON_LG);
        let group = row![context(app, &look, &plan), line]
            .spacing(SP2)
            .align_y(Vertical::Center);
        utilities.push(container(group).padding(Padding::ZERO.right(SP1)).into());
    }
    if plan.rings {
        let rings = limits::rings(app, &look, limits::usage(app), plan.limits);
        utilities.push(container(rings).padding(Padding::ZERO.right(SP2)).into());
    }
    if let Some(face) = limits::face(app) {
        utilities.push(limits::account_button(&look, &face, app.show_limits));
    }
    let tool =
        |icon, tip, on, message| ui::icon_btn(&look, icon, tip, IconSize::Lg, on, Some(message));
    utilities.push(tool(
        icons::SEARCH,
        "Search",
        false,
        Msg::Commands(crate::app::palette::CommandMsg::Open),
    ));
    utilities.push(tool(
        ui::frame_icons::CLIPBOARD,
        "Clipboard history",
        app.clips.open,
        Msg::Clips(ClipsMsg::Toggle),
    ));
    utilities.push(ui::spotlight::mark("tour-notifications", bell(app, &look)));
    utilities.push(tool(
        icons::SETTINGS,
        "Settings",
        app.show_settings,
        Msg::ToggleSettings,
    ));
    let main = Msg::StartUi(crate::app::start_flow::StartMsg::New(
        crate::app::start_new::NewMsg::Open,
    ));
    let new_session = ui::split(
        &look,
        Kind::Primary,
        Size::Md,
        if plan.long_new { "New session" } else { "" },
        None,
        app.show_new,
        main,
        Msg::ToggleNew,
    );
    let mut logo = row![ui::logo_button(&look, Msg::ToggleMore)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    if plan.title {
        logo = logo.push(ui::line(&look, Role::CardTitle, ui::Ink::Text, "Dawsha"));
    }
    ui::top_bar(
        &look,
        logo.into(),
        views,
        any.then(|| middle.into()),
        utilities,
        ui::spotlight::mark("tour-new-session", new_session),
    )
}

/// The bell; while something is unread its count stands beside it and in its name.
fn bell<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let toggle = Msg::Notes(NotesMsg::Toggle);
    let unread = crate::notify_history::unread_count(&app.notes.rows);
    if unread == 0 {
        return ui::icon_btn(
            look,
            icons::BELL,
            "Notifications",
            IconSize::Md,
            app.notes.open,
            Some(toggle),
        );
    }
    ui::icon_btn_counted(
        look,
        icons::BELL,
        format!("Notifications, {unread} unread"),
        app.notes.open,
        Some(toggle),
        unread,
    )
}
