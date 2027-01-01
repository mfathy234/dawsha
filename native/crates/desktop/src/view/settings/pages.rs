//! The Pages card of Settings > Appearance: a switch for each page of the bar.

use super::{Item, Keys, PAGES_CARD};
use crate::app::page_bar::PagesMsg;
use crate::app::{App, Msg};
use crate::page_bar::Page;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Element, Length, Padding};

const ROW: f32 = 40.0;

fn show_all<'a>(look: &Look) -> Item<'a> {
    let press = Msg::Pages(PagesMsg::ShowAll);
    let title = "Show every page";
    let hint = crate::shortcuts::shown("Find a hidden page under More or with search (Ctrl+K).");
    let button = ui::btn(look, Kind::Ghost, "Show all").on_press(press.clone());
    let face = container(ui::pref_row(look, title, Some(hint.clone()), button))
        .id(iced::widget::Id::new(PAGES_CARD));
    Item::new(
        super::words(title, Some(&hint)),
        face,
        Keys::press(Some(press)),
    )
}

fn page_row<'a>(app: &App, look: &Look, page: Page) -> Item<'a> {
    let hidden = app.settings.pages.is_hidden(page);
    let (end, press): (Element<'a, Msg>, Option<Msg>) = if page == Page::Sessions {
        let locked = row![
            ui::icon_sized(icons::LOCK, ui::tokens::ICON_SM, look.p.text3),
            ui::line(look, Role::Secondary, Ink::Text3, "Always shown"),
        ]
        .spacing(6)
        .align_y(Vertical::Center);
        (locked.into(), None)
    } else {
        let change = Msg::Pages(PagesMsg::Set(page, !hidden));
        let send = change.clone();
        let switch = ui::toggle(look, !hidden, move |_| send.clone());
        (switch, Some(change))
    };
    let face = container(
        row![
            ui::icon_sized(page.icon(), ui::tokens::ICON_XL, look.p.text2),
            container(ui::line(look, Role::Body, Ink::Text, page.label())).width(Length::Fill),
            end,
        ]
        .spacing(ui::tokens::SP4)
        .align_y(Vertical::Center),
    )
    .height(Length::Fixed(ROW))
    .align_y(Vertical::Center)
    .padding(Padding::from([0.0, ui::tokens::SP4]));
    Item::new(
        super::words(page.label(), Some("Pages")),
        face,
        Keys::press(press),
    )
}

pub(super) fn rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let mut items = vec![show_all(look)];
    items.extend(Page::ALL.into_iter().map(|page| page_row(app, look, page)));
    items
}
