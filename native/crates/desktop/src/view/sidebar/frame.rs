//! The Sidebar frame: what the top bar holds, at the head and the foot of the sidebar.

use super::super::top_bar;
use crate::app::clips::ClipsMsg;
use crate::app::page_bar::{open_page, PageMenu, PagesMsg};
use crate::app::palette::CommandMsg;
use crate::app::{App, Msg};
use crate::page_bar::{fold, Page};
use crate::ui::frame::{nav_current, nav_row, nav_row_ending, new_pill, NAV_ROW, NEW_PILL};
use crate::ui::tokens::{H_LG, H_MD, ICON_MD, ICON_SM, SP1, SP2};
use crate::ui::{self, icons, IconSize, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

const HEAD_ROW: f32 = 36.0;
/// Kept for the list of projects and sessions before pages fold into More.
const LIST_ROOM: f32 = 200.0;

/// What the open sidebar holds besides the rows of pages and the list.
fn around_list(app: &App) -> f32 {
    let head = SP2 + HEAD_ROW + NEW_PILL + 1.0 + NAV_ROW + 1.0 + SP1;
    head + super::HEAD + 1.0 + super::FOOT + foot(app)
}

/// The rows under the list in the Sidebar frame: Settings, and the account when one is known.
pub(super) fn foot(app: &App) -> f32 {
    let account = usize::from(top_bar::account_name(app).is_some());
    1.0 + 2.0 * SP1 + (1 + account) as f32 * NAV_ROW
}

/// What the rail holds besides the marks of pages: its other marks, the dividers and the gaps between.
fn around_tiles() -> f32 {
    let marks = 8.0 * (H_LG + SP1);
    SP2 + SP1 + marks + 2.0 * (1.0 + SP1) + SP1 + SP1
}

/// The pages that stand in the frame and those folded into More for want of height, in the sidebar or its rail.
fn stood(app: &App, rail: bool) -> (Vec<Page>, Vec<Page>) {
    let (around, row) = if rail {
        (around_tiles(), H_MD + SP1)
    } else {
        (around_list(app), NAV_ROW + 1.0)
    };
    let room = ((app.window.height - around - LIST_ROOM) / row).max(0.0) as usize;
    let open = open_page(app);
    let pages = &app.settings.pages;
    let more = pages.hidden().next().is_some();
    fold(&pages.in_bar(open), open, more, room)
}

fn rows(app: &App, rail: bool) -> usize {
    let (listed, folded) = stood(app, rail);
    listed.len() + usize::from(top_bar::has_more(app, &folded))
}

/// The height of the frame's head in the open sidebar: Search and the pages listed.
pub(super) fn top_height(app: &App) -> f32 {
    let rows = rows(app, false) + 1;
    SP2 + HEAD_ROW + NEW_PILL + 1.0 + rows as f32 * (NAV_ROW + 1.0) + SP1
}

/// Where the rail's project tiles start under the frame's marks.
pub(super) fn rail_height(app: &App) -> f32 {
    SP2 + 5.0 * (H_LG + SP1) + rows(app, true) as f32 * (NAV_ROW + 1.0) + SP2
}

/// The More row: how many pages are hidden or folded, or what waits on them.
fn more_row<'a>(app: &'a App, look: &Look, folded: &[Page]) -> Element<'a, Msg> {
    let waiting = top_bar::more_waiting(app, folded);
    let number = if waiting > 0 {
        ui::nav::page_count(look, ui::Tone::Needs, waiting)
    } else {
        let away = app.settings.pages.hidden().count() + folded.len();
        ui::line(look, Role::Secondary, ui::Ink::Text3, away.to_string()).into()
    };
    let chevron = ui::icon_sized(icons::CHEVRON_RIGHT, ICON_SM, look.p.text3);
    let trailing = row![number, chevron]
        .spacing(SP1)
        .align_y(Alignment::Center);
    let face = nav_row_ending(
        look,
        ui::icon_sized(icons::MORE, ICON_MD, look.p.text2),
        "More",
        Some(trailing.into()),
        false,
        Msg::Pages(PagesMsg::Menu(Some(PageMenu::More))),
    );
    top_bar::more_anchor(app, look, folded, face)
}

fn main_press() -> Msg {
    Msg::StartUi(crate::app::start_flow::StartMsg::New(
        crate::app::start_new::NewMsg::Open,
    ))
}

fn tools<'a>(app: &'a App, look: &Look) -> [Element<'a, Msg>; 2] {
    let clipboard = ui::icon_btn(
        look,
        ui::frame_icons::CLIPBOARD,
        "Clipboard history",
        IconSize::Md,
        app.clips.open,
        Some(Msg::Clips(ClipsMsg::Toggle)),
    );
    let bell = top_bar::bell(app, look, IconSize::Md);
    [clipboard, ui::spotlight::mark("tour-notifications", bell)]
}

pub(super) fn top<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let [clipboard, bell] = tools(app, look);
    let head = row![
        ui::logo_button(look, Msg::ToggleMore),
        ui::line(look, Role::CardTitle, ui::Ink::Text, "Dawsha"),
        Space::new().width(Length::Fill),
        clipboard,
        bell,
    ]
    .spacing(SP1)
    .height(Length::Fixed(HEAD_ROW))
    .align_y(Alignment::Center);
    let new = row![
        ui::spotlight::mark("tour-new-session", new_pill(look, main_press())),
        ui::icon_btn(
            look,
            icons::CHEVRON_DOWN,
            "More ways to start a session",
            IconSize::Md,
            app.show_new,
            Some(Msg::ToggleNew),
        ),
    ]
    .align_y(Alignment::Center);
    let search = nav_row(
        look,
        ui::icon_sized(icons::SEARCH, ICON_MD, look.p.text2),
        "Search",
        Some(crate::commands::palette_label(app)),
        false,
        Msg::Commands(CommandMsg::Open),
    );
    let mut list = column![head, new, search].spacing(1);
    let (listed, folded) = stood(app, false);
    for (page, entry) in top_bar::entries(app, &listed) {
        let line = if entry.current {
            nav_current(look, entry.icon, entry.label, entry.on_press)
        } else {
            let number = (entry.count > 0)
                .then(|| ui::nav::page_count(look, ui::Tone::Neutral, entry.count));
            nav_row_ending(
                look,
                ui::icon_sized(entry.icon, ICON_MD, look.p.text2),
                entry.label,
                number,
                false,
                entry.on_press,
            )
        };
        let line = ui::spotlight::mark_view(entry.label, line);
        list = list.push(top_bar::page_anchor(app, look, page, line));
    }
    if top_bar::has_more(app, &folded) {
        list = list.push(more_row(app, look, &folded));
    }
    container(list)
        .height(Length::Fixed(top_height(app)))
        .padding(Padding {
            top: SP2,
            right: SP2,
            bottom: 0.0,
            left: SP2,
        })
        .clip(true)
        .into()
}

pub(super) fn bottom<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let settings = nav_row(
        look,
        ui::icon_sized(icons::SETTINGS, ICON_MD, look.p.text2),
        "Settings",
        None,
        app.show_settings,
        Msg::ToggleSettings,
    );
    let mut foot = column![settings];
    if let Some(name) = top_bar::account_name(app) {
        foot = foot.push(nav_row(
            look,
            ui::icon_sized(icons::KEY, ICON_MD, look.p.text2),
            name,
            None,
            app.show_limits,
            Msg::ToggleLimitsAtFoot,
        ));
    }
    column![
        ui::seam(look),
        container(foot).padding(Padding::from([SP1, SP2])),
    ]
    .into()
}

pub(super) fn rail_top<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let tool =
        |icon, tip, on, message| ui::icon_btn(look, icon, tip, IconSize::Lg, on, Some(message));
    let [clipboard, bell] = tools(app, look);
    let mut marks = column![
        ui::logo_button(look, Msg::ToggleMore),
        tool(icons::PLUS, "New session", app.show_new, Msg::ToggleNew),
        tool(
            icons::SEARCH,
            "Search",
            false,
            Msg::Commands(CommandMsg::Open)
        ),
        clipboard,
        bell,
    ]
    .spacing(SP1)
    .align_x(Alignment::Center);
    let (listed, folded) = stood(app, true);
    for (page, entry) in top_bar::entries(app, &listed) {
        let tool = ui::icon_btn(
            look,
            entry.icon,
            entry.label,
            IconSize::Md,
            entry.current,
            Some(entry.on_press),
        );
        let tool = ui::spotlight::mark_view(entry.label, tool);
        marks = marks.push(top_bar::page_anchor(app, look, page, tool));
    }
    if top_bar::has_more(app, &folded) {
        let more = ui::icon_btn_badged(
            look,
            icons::MORE,
            "More",
            IconSize::Md,
            app.pages_bar.menu == Some(PageMenu::More),
            Some(Msg::Pages(PagesMsg::Menu(Some(PageMenu::More)))),
            top_bar::more_waiting(app, &folded),
        );
        marks = marks.push(top_bar::more_anchor(app, look, &folded, more));
    }
    marks.into()
}
