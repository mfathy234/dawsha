//! The single top bar: the logo, the views, the Sessions layouts, utilities and New session.
//! Built only from the design system (`crate::ui`).

mod limits;
mod menus;

pub(super) use menus::{more_menu, new_session_menu, status_toast, view_menu};

use crate::app::clips::{ClipsMsg, NotesMsg};
use crate::app::{App, Layout, Msg};
use crate::theme::Palette;
use crate::ui::nav::NavEntry;
use crate::ui::tokens::{H_LG, H_MD, SP1, SP2, SP3, SP4, SP_H};
use crate::ui::{self, icons, IconSize, Kind, Look, Role, SegStyle, Size};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::alignment::Vertical;
use iced::widget::{responsive, row};
use iced::{Element, Length};

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    matches!(layout, Layout::Grid | Layout::Focus | Layout::Chat)
}

const VIEWS: [(&str, Layout, icons::Icon); 9] = [
    ("Home", Layout::Home, icons::NAV_HOME),
    ("Sessions", Layout::Grid, icons::TERMINAL),
    ("Missions", Layout::Missions, icons::NAV_MISSIONS),
    ("Files", Layout::Files, icons::FOLDER),
    ("Work", Layout::Delivery, icons::NAV_WORK),
    ("Board", Layout::TeamBoard, icons::NAV_BRIEF),
    ("HTTP", Layout::Http, icons::NAV_HTTP),
    ("Tools", Layout::Tools, icons::NAV_TOOLS),
    ("Services", Layout::Services, icons::LAYOUT),
];

/// Under this width the views are icons.
const ICONS_UNDER: f32 = 1100.0;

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

/// The width a view's pill takes in the switch, with the gap after it.
fn view_width(label: &str) -> f32 {
    ui::text_width(label, Role::Label, None) + 2.0 * SP3 + SP_H
}

/// What the bar shows at one width.
struct Plan {
    icons: bool,
    title: bool,
    view_button: bool,
    rings: bool,
    account: bool,
    long_new: bool,
    nav: f32,
}

impl Plan {
    /// Where the View menu hangs: under its button.
    fn view_menu_x(&self) -> f32 {
        SP4 + logo_width(self.title) + SP2 + self.nav + SP2 + SEGMENTS
    }
}

const SEGMENTS: f32 = 188.0;
const VIEW_BUTTON: f32 = 84.0;
const NEEDS: f32 = 104.0;
const UPDATE: f32 = 128.0;
const ACCOUNT: f32 = 130.0;
const NEW_LONG: f32 = 150.0;
const NEW_SHORT: f32 = 66.0;

fn logo_width(title: bool) -> f32 {
    H_MD + if title { 64.0 } else { 0.0 }
}

/// Decides what fits: first the words of the views, then the rings, the account name, the View
/// button (also in the logo's menu) and the words of New session.
fn plan(app: &App, width: f32) -> Plan {
    let words: f32 = VIEWS.iter().map(|(label, ..)| view_width(label)).sum();
    let current = VIEWS
        .iter()
        .find(|(_, layout, _)| is_current(app, *layout))
        .map_or(0.0, |(label, ..)| view_width(label));
    let shown = if current > 0.0 { 1.0 } else { 0.0 };
    let as_icons = (VIEWS.len() as f32 - shown) * (H_LG + SP_H) + current;
    let sessions = is_sessions(app.layout);
    let usage = limits::width(&limits::usage(app));
    let mut plan = Plan {
        icons: width < ICONS_UNDER,
        title: width > 1720.0,
        view_button: sessions,
        rings: usage > 0.0,
        account: limits::account(app).is_some(),
        long_new: true,
        nav: words,
    };
    let need = |plan: &Plan| {
        let mut sum = 2.0 * SP4 + logo_width(plan.title) + plan.nav + 4.0 * (H_LG + SP1);
        sum += if plan.long_new { NEW_LONG } else { NEW_SHORT };
        sum += 7.0 * SP2;
        if sessions {
            sum += SEGMENTS;
        }
        if plan.view_button {
            sum += VIEW_BUTTON;
        }
        if app.waiting > 0 {
            sum += NEEDS;
        }
        if show_pill(&app.update) {
            sum += UPDATE;
        }
        if plan.rings {
            sum += usage;
        }
        if plan.account {
            sum += ACCOUNT;
        }
        sum
    };
    if plan.icons || need(&plan) > width {
        plan.icons = true;
        plan.nav = as_icons;
    }
    if need(&plan) > width {
        plan.account = false;
    }
    if need(&plan) > width {
        plan.rings = false;
    }
    if need(&plan) > width {
        plan.view_button = false;
    }
    if need(&plan) > width {
        plan.long_new = false;
    }
    plan
}

pub(super) fn top_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    responsive(move |size| bar_at(app, p, size.width))
        // Without this the bar takes a share of the window's height instead of its own.
        .height(Length::Shrink)
        .into()
}

fn context<'a>(app: &'a App, look: &Look, view_button: bool) -> Element<'a, Msg> {
    let seg = |label: &'static str, layout: Layout| {
        ui::segment(label, app.layout == layout, Msg::SetLayout(layout))
    };
    let segments = ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        vec![
            seg("Grid", Layout::Grid),
            seg("Focus", Layout::Focus),
            seg("Chat", Layout::Chat),
        ],
    );
    let mut group = row![segments].spacing(SP1).align_y(Vertical::Center);
    if view_button {
        group = group.push(
            ui::btn(look, Kind::Ghost, "View")
                .size(Size::Sm)
                .trailing(icons::CHEVRON_DOWN)
                .on_press(Msg::ToggleViewMenu),
        );
    }
    group.into()
}

fn bar_at(app: &App, p: Palette, width: f32) -> Element<'_, Msg> {
    let look = Look::new(p);
    let plan = plan(app, width);
    let entries = VIEWS
        .iter()
        .map(|&(label, layout, icon)| NavEntry {
            label,
            icon,
            current: is_current(app, layout),
            on_press: Msg::SetLayout(layout),
        })
        .collect();
    let views = ui::nav::nav(&look, entries, plan.icons);
    let mut middle = row![].spacing(SP2).align_y(Vertical::Center);
    let mut any = false;
    if is_sessions(app.layout) {
        middle = middle.push(context(app, &look, plan.view_button));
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
        utilities.push(limits::rings(app, &look, limits::usage(app)));
    }
    if let Some(name) = limits::account(app).filter(|_| plan.account) {
        utilities.push(
            ui::btn(&look, Kind::Ghost, name)
                .size(Size::Sm)
                .on_press(Msg::OpenAccountSwitcher)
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
    utilities.push(tool(
        icons::BELL,
        "Notifications",
        app.notes.open,
        Msg::Notes(NotesMsg::Toggle),
    ));
    utilities.push(tool(
        icons::SETTINGS,
        "Settings",
        app.show_settings,
        Msg::ToggleSettings,
    ));
    let main = if app.link.is_some() {
        Msg::Start(1)
    } else {
        Msg::ToggleNew
    };
    let new_session = ui::split(
        &look,
        Kind::Primary,
        Size::Lg,
        if plan.long_new { "New session" } else { "" },
        None,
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
        new_session,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::theme::palette;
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
                        top_bar(&app, palette(app.settings.theme, app.settings.accent)),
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
        let look = Look::new(palette(settings.theme, settings.accent));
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
