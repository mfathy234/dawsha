//! The pages of the bar: which stand in it, More for the hidden ones, and a page's own menu. The Sidebar frame and
//! its rail list the same.

use super::plan::Plan;
use crate::app::notebook::page_press;
use crate::app::page_bar::{open_page, PageMenu, PagesMsg};
use crate::app::sessions::SessionsMsg;
use crate::app::{App, Layout, Msg};
use crate::page_bar::Page;
use crate::ui::nav::NavEntry;
use crate::ui::tokens::{H_LG, ICON_MD, SP2};
use crate::ui::{self, icons, Ink, Lead, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{container, mouse_area, row};
use iced::{Element, Length, Padding};

const PAGE_MENU: f32 = 200.0;
const SESSIONS_MENU: f32 = 220.0;
const MORE_MENU: f32 = 260.0;

fn pages(message: PagesMsg) -> Msg {
    Msg::Pages(message)
}

/// What waits on a page: suggested facts on Notes, and the runs that ask the person.
fn waiting(app: &App, page: Page) -> usize {
    match page {
        Page::Notes => app.knowledge.waiting,
        Page::Orchestrator => app.orch_asks().count(),
        _ => 0,
    }
}

fn entry(app: &App, page: Page) -> NavEntry<Msg> {
    NavEntry {
        label: page.label(),
        icon: page.icon(),
        current: open_page(app) == Some(page),
        on_press: match page {
            Page::Sessions => Msg::Sessions(SessionsMsg::Open),
            Page::Skills if app.layout == Layout::Skills => Msg::SetLayout(Layout::Grid),
            _ => page_press(app, page),
        },
        count: waiting(app, page),
    }
}

/// The pages standing in the bar, in their order.
pub(in crate::view) fn entries(app: &App) -> Vec<(Page, NavEntry<Msg>)> {
    app.settings
        .pages
        .in_bar(open_page(app))
        .into_iter()
        .map(|page| (page, entry(app, page)))
        .collect()
}

/// Whether there is a More entry: only while something is hidden, or `folded` for want of room.
pub(in crate::view) fn has_more(app: &App, folded: &[Page]) -> bool {
    !folded.is_empty() || app.settings.pages.hidden().next().is_some()
}

/// What waits on the hidden and the `folded` pages that do not stand in the bar.
pub(in crate::view) fn more_waiting(app: &App, folded: &[Page]) -> usize {
    let open = open_page(app);
    app.settings
        .pages
        .hidden()
        .chain(folded.iter().copied())
        .filter(|page| open != Some(*page))
        .map(|page| waiting(app, page))
        .sum()
}

/// `face` with the page's menu: a right press opens it.
pub(in crate::view) fn page_anchor<'a>(
    app: &'a App,
    look: &Look,
    page: Page,
    face: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let menu = PageMenu::Page(page);
    let area = mouse_area(face).on_right_press(pages(PagesMsg::Menu(Some(menu))));
    let open = (app.pages_bar.menu == Some(menu)).then(|| page_menu(app, look, page));
    ui::anchored_start(area, open, pages(PagesMsg::Menu(None)))
}

/// `face` with the menu of hidden pages under it while that is open.
pub(in crate::view) fn more_anchor<'a>(
    app: &'a App,
    look: &Look,
    folded: &[Page],
    face: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let open = (app.pages_bar.menu == Some(PageMenu::More)).then(|| more_menu(app, look, folded));
    ui::anchored_start(face, open, pages(PagesMsg::Menu(None)))
}

/// A menu row that only says something.
fn quiet_row<'a>(look: &Look, icon: icons::Icon, label: &'static str) -> Element<'a, Msg> {
    let content = row![
        ui::icon_sized(icon, ICON_MD, look.p.text3),
        ui::line(look, Role::Body, Ink::Text3, label),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    container(content)
        .height(Length::Fixed(H_LG))
        .width(Length::Fill)
        .align_y(Vertical::Center)
        .padding(Padding::from([0.0, 10.0]))
        .into()
}

fn item<'a>(look: &Look, icon: icons::Icon, label: String, message: PagesMsg) -> Element<'a, Msg> {
    ui::menu_item(
        look,
        Lead::Icon(icon),
        label,
        None,
        false,
        Some(pages(message)),
    )
}

fn page_menu<'a>(app: &'a App, look: &Look, page: Page) -> Element<'a, Msg> {
    let name = page.label();
    let (first, width) = if page == Page::Sessions {
        let row = quiet_row(look, icons::LOCK, "Sessions always stays");
        (row, SESSIONS_MENU)
    } else if app.settings.pages.is_hidden(page) {
        let label = format!("Keep {name} in the bar");
        let row = item(look, icons::PIN, label, PagesMsg::Set(page, false));
        (row, PAGE_MENU)
    } else {
        let label = format!("Hide {name}");
        let row = item(look, icons::EYE_OFF, label, PagesMsg::Set(page, true));
        (row, PAGE_MENU)
    };
    let choose = item(
        look,
        icons::SETTINGS,
        "Choose pages…".into(),
        PagesMsg::Choose,
    );
    ui::menu(look, width, vec![first, ui::menu_separator(look), choose])
}

/// One hidden page: a press opens it; under the pointer it offers "Show in bar".
fn hidden_row<'a>(app: &'a App, look: &Look, page: Page) -> Element<'a, Msg> {
    let look = *look;
    let hovered = app.pages_bar.hover == Some(page);
    let mut content = row![
        ui::icon_sized(page.icon(), ICON_MD, look.p.text2),
        container(ui::line(&look, Role::Body, Ink::Text, page.label())).width(Length::Fill),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let facts = waiting(app, page);
    if facts > 0 && !hovered {
        let what = if facts == 1 { "fact" } else { "facts" };
        content = content.push(ui::line(
            &look,
            Role::Secondary,
            Ink::Needs,
            format!("{facts} {what} to review"),
        ));
    }
    let body = ui::page_menu::pin_row(
        &look,
        content.into(),
        hovered,
        ("Show in bar", pages(PagesMsg::Set(page, false))),
        pages(PagesMsg::Open(page)),
    );
    mouse_area(body)
        .on_enter(pages(PagesMsg::Hover(page)))
        .on_exit(pages(PagesMsg::Unhover(page)))
        .into()
}

fn more_menu<'a>(app: &'a App, look: &Look, folded: &[Page]) -> Element<'a, Msg> {
    let mut items = Vec::new();
    // Taken from the end of the bar, so the last one folded stands first there.
    for page in folded.iter().rev() {
        let open = PagesMsg::Open(*page);
        items.push(item(look, page.icon(), page.label().into(), open));
    }
    if has_more(app, &[]) {
        items.push(ui::menu_group(look, "Hidden pages"));
    }
    for page in app.settings.pages.hidden() {
        items.push(hidden_row(app, look, page));
    }
    items.push(ui::menu_separator(look));
    items.push(item(
        look,
        icons::SETTINGS,
        "Choose pages…".into(),
        PagesMsg::Choose,
    ));
    ui::menu(look, MORE_MENU, items)
}

fn more_pill<'a>(app: &'a App, look: &Look, plan: &Plan) -> Element<'a, Msg> {
    let face = ui::page_menu::more_pill(
        look,
        plan.icons,
        more_waiting(app, &plan.folded),
        app.pages_bar.menu == Some(PageMenu::More),
        pages(PagesMsg::Menu(Some(PageMenu::More))),
    );
    more_anchor(app, look, &plan.folded, face)
}

/// The top bar's switch of pages, with More at its end. A page joining or leaving widens or narrows into place.
pub(super) fn strip<'a>(app: &'a App, look: &Look, plan: &Plan) -> Element<'a, Msg> {
    let open = open_page(app);
    let moving = app
        .pages_bar
        .since
        .filter(|since| ui::motion::moving(*since, ui::motion::PILL));
    let moved = |page: Page, joined: bool| app.pages_bar.moved.contains(&(page, joined));
    let shown = app.settings.pages.in_bar(open);
    let listed: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|page| shown.contains(page) || (moving.is_some() && moved(*page, false)))
        .filter(|page| !plan.folded.contains(page))
        .collect();
    let entries = listed.iter().map(|page| entry(app, *page)).collect();
    let wrap = |at: usize, face: Element<'a, Msg>| {
        let page = listed[at];
        let joins = shown.contains(&page);
        let since = app.pages_bar.since.filter(|_| moved(page, joins));
        let face = ui::fold::fold_across(face, since, joins);
        page_anchor(app, look, page, face)
    };
    let more = has_more(app, &plan.folded).then(|| more_pill(app, look, plan));
    ui::nav::nav(look, entries, plan.icons, wrap, more)
}

/// How many rows of pages the frame lists, More included.
pub(in crate::view) fn rows(app: &App) -> usize {
    app.settings.pages.in_bar(open_page(app)).len() + usize::from(has_more(app, &[]))
}
