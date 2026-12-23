//! The single top bar: the logo, the views, the Sessions layouts, utilities and New session.
//! Built only from the design system (`crate::ui`).

mod framed;
pub(in crate::view) mod limits;
mod menus;
mod plan;

pub(super) use framed::{frame_bar, rings_room};
pub(super) use menus::{more_menu, new_session_menu, status_toast, view_menu};

use crate::app::clips::{ClipsMsg, NotesMsg};
use crate::app::{App, Layout, Msg};
use crate::theme::Palette;
use crate::ui::nav::NavEntry;
use crate::ui::tokens::{SP1, SP2};
use crate::ui::{self, frame_icons, icons, IconSize, Kind, Look, Role, Size};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::alignment::Vertical;
use iced::widget::{responsive, row};
use iced::{Element, Length};
use plan::{plan, Plan};

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    crate::app::sessions::is_sessions(layout)
}

const VIEWS: [(&str, Layout, icons::Icon); 10] = [
    ("Home", Layout::Home, icons::NAV_HOME),
    ("Board", Layout::TeamBoard, icons::NAV_BRIEF),
    ("Sessions", Layout::Grid, icons::TERMINAL),
    ("Missions", Layout::Missions, icons::NAV_MISSIONS),
    ("Files", Layout::Files, icons::FOLDER),
    ("Work", Layout::Delivery, icons::NAV_WORK),
    ("Skills", Layout::Skills, icons::NAV_SKILLS),
    ("HTTP", Layout::Http, icons::NAV_HTTP),
    ("Tools", Layout::Tools, icons::NAV_TOOLS),
    ("Services", Layout::Services, icons::LAYOUT),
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
    limits::account(app)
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
            };
            (entry, tip)
        })
        .collect();
    let switch = ui::nav::layout_switch(look, entries, plan.words);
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
    if is_sessions(app.layout) && !app.show_settings {
        middle = middle.push(context(app, &look, &plan));
        any = true;
    }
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
        middle = middle.push(
            ui::btn(&look, Kind::Default, pill_label(&app.update))
                .size(Size::Sm)
                .on_press_maybe(action),
        );
        any = true;
    }
    let mut utilities: Vec<Element<'_, Msg>> = Vec::new();
    if plan.rings {
        utilities.push(limits::rings(
            app,
            &look,
            limits::usage(app),
            plan.compact(),
            plan.marks,
        ));
    }
    if let Some(name) = limits::account(app).filter(|_| plan.account) {
        utilities.push(
            ui::btn(&look, Kind::Ghost, name)
                .size(Size::Sm)
                .on_press(Msg::ToggleLimits)
                .into(),
        );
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::ui::tokens::TOP_BAR;
    use iced::advanced::layout::{Limits, Node};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::Tree;
    use iced::{Pixels, Size as Area};

    fn lay_out(mut element: Element<'_, Msg>, width: f32) -> Node {
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            crate::ui::fonts::ui(),
            Pixels(13.0),
            Some("tiny-skia"),
        ))
        .expect("a software renderer");
        let mut tree = Tree::new(&element);
        let limits = Limits::new(Area::ZERO, Area::new(width, 700.0));
        element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits)
    }

    fn app(layout: Layout, waiting: usize) -> App {
        let mut app = App::new(None, String::new(), Settings::default());
        app.layout = layout;
        app.waiting = waiting;
        app
    }

    #[test]
    fn the_bar_is_one_line_and_nothing_is_cut() {
        for layout in [Layout::Home, Layout::Grid, Layout::Services] {
            for waiting in [0, 3] {
                let app = app(layout, waiting);
                for width in [1000.0, 1280.0, 1600.0, 2200.0] {
                    let node = lay_out(
                        top_bar(&app, crate::theme::palette_of(&app.settings)),
                        width,
                    );
                    let at = format!("{layout:?}, {waiting} waiting, {width}");
                    assert_eq!(node.size().height, TOP_BAR, "{at}");
                    let bar = &node.children()[0].children()[0].children()[0];
                    let parts = bar.children();
                    let last = &parts[parts.len() - 1];
                    let end = last.bounds().x + last.size().width;
                    assert!(end <= bar.size().width + 0.5, "{at}: ends at {end}");
                    let middle = bar.size().height / 2.0;
                    for (i, part) in parts.iter().enumerate() {
                        let centre = part.bounds().y + part.size().height / 2.0;
                        if part.size().height > 0.0 {
                            assert!((centre - middle).abs() <= 1.0, "{at}: part {i} at {centre}");
                        }
                    }
                    assert!(
                        parts.iter().all(|p| p.size().height <= TOP_BAR),
                        "{at}: something wrapped"
                    );
                }
            }
        }
    }

    #[test]
    fn views_are_words_when_wide_and_icons_when_narrow() {
        let app = app(Layout::Home, 0);
        assert!(!plan(&app, 1600.0).icons);
        assert!(plan(&app, 1000.0).icons);
        assert!(plan(&app, 1800.0).title);
    }

    #[test]
    fn a_list_row_title_keeps_one_line_in_the_middle_of_the_row() {
        let settings = Settings::default();
        let look = Look::new(crate::theme::palette_of(&settings));
        let long = "a very long session title that cannot fit in a narrow side panel";
        for title in ["build", long] {
            let row: Element<'_, Msg> = ui::list_row(&look, title).into();
            let node = lay_out(row, 220.0);
            let content = &node.children()[0].children()[0];
            let words = &content.children()[0];
            assert_eq!(words.size().height, 20.0, "{title}");
            let above = content.bounds().y + words.bounds().y;
            let below = node.size().height - above - words.size().height;
            assert!((above - below).abs() <= 1.0, "{title}: {above} and {below}");
        }
    }
}
