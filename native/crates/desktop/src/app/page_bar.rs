//! What a person does with the bar's pages: hide, show, open one from More and keep it, and what of the bar is
//! opening or closing.

use super::{change_settings, update, App, Msg, SettingsSection};
use crate::page_bar::Page;
use iced::Task;
use std::time::Instant;

/// A menu of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageMenu {
    /// The hidden pages.
    More,
    /// The right-click menu of one page.
    Page(Page),
}

#[derive(Debug, Default)]
pub struct BarState {
    pub menu: Option<PageMenu>,
    /// The row of the More menu under the pointer.
    pub hover: Option<Page>,
    /// The pages that stood in the bar at the last message.
    seen: Option<Vec<Page>>,
    /// The pages that joined (`true`) or left the bar, and when.
    pub moved: Vec<(Page, bool)>,
    pub since: Option<Instant>,
    /// The hidden page "Keep in the bar" is being offered for.
    pub offer: Option<Page>,
}

#[derive(Debug, Clone)]
pub enum PagesMsg {
    Menu(Option<PageMenu>),
    Hover(Page),
    Unhover(Page),
    /// Hide it, or show it again.
    Set(Page, bool),
    ShowAll,
    /// A row of the More menu was pressed.
    Open(Page),
    /// "Choose pages…": the switches in Settings.
    Choose,
    DismissOffer,
}

/// The page on screen; none while Settings stand over it.
pub(crate) fn open_page(app: &App) -> Option<Page> {
    (!app.show_settings).then(|| Page::of(app.layout)).flatten()
}

/// Notes which pages joined or left the bar, whatever moved them.
pub(super) fn settle(app: &mut App) {
    let open = open_page(app);
    let now = app.settings.pages.in_bar(open);
    if app
        .pages_bar
        .offer
        .is_some_and(|page| open != Some(page) || !app.settings.pages.is_hidden(page))
    {
        app.pages_bar.offer = None;
    }
    if app.pages_bar.seen.as_ref() == Some(&now) {
        return;
    }
    if let Some(before) = app.pages_bar.seen.take() {
        let joined = now.iter().filter(|page| !before.contains(page));
        let left = before.iter().filter(|page| !now.contains(page));
        app.pages_bar.moved = joined
            .map(|page| (*page, true))
            .chain(left.map(|page| (*page, false)))
            .collect();
        app.pages_bar.since = Some(Instant::now());
    }
    app.pages_bar.seen = Some(now);
}

pub(super) fn apply(app: &mut App, message: PagesMsg) -> Task<Msg> {
    match message {
        PagesMsg::Menu(menu) => {
            app.pages_bar.hover = None;
            app.pages_bar.menu = menu.filter(|menu| app.pages_bar.menu != Some(*menu));
            if app.pages_bar.menu.is_some() {
                app.show_more = false;
                app.show_new = false;
                app.show_view_menu = false;
                app.show_limits = false;
                app.clips.open = false;
                app.notes.open = false;
                app.sidebar.menu = None;
            }
        }
        PagesMsg::Hover(page) => app.pages_bar.hover = Some(page),
        PagesMsg::Unhover(page) => {
            if app.pages_bar.hover == Some(page) {
                app.pages_bar.hover = None;
            }
        }
        PagesMsg::Set(page, hidden) => {
            app.pages_bar.menu = None;
            change_settings(app, |settings| settings.pages.set_hidden(page, hidden));
            super::panes::resize_all(app);
        }
        PagesMsg::ShowAll => {
            change_settings(app, |settings| settings.pages.show_all());
            super::panes::resize_all(app);
        }
        PagesMsg::Open(page) => {
            app.pages_bar.menu = None;
            let task = update(app, super::notebook::page_press(app, page));
            if app.settings.pages.is_hidden(page) && !app.settings.pages.was_offered(page) {
                app.pages_bar.offer = Some(page);
                change_settings(app, |settings| settings.pages.offer(page));
            }
            return task;
        }
        PagesMsg::Choose => return choose(app),
        PagesMsg::DismissOffer => app.pages_bar.offer = None,
    }
    Task::none()
}

fn choose(app: &mut App) -> Task<Msg> {
    app.pages_bar.menu = None;
    let opening = if app.show_settings {
        Task::none()
    } else {
        update(app, Msg::ToggleSettings)
    };
    app.settings_screen.query.clear();
    let section = update(
        app,
        Msg::SettingsSectionChanged(SettingsSection::Appearance),
    );
    let scroll = crate::view::settings_scroll_id();
    let target = iced::widget::Id::new(crate::view::PAGES_CARD);
    let find = crate::ui::reveal::Reveal::new(scroll.clone(), target);
    let reveal = iced::advanced::widget::operate(find).then(move |y| {
        iced::widget::operation::scroll_to(
            scroll.clone(),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    });
    Task::batch([opening, section, reveal])
}
