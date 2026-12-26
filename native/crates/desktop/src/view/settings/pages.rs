//! The Pages card of Settings > Appearance: a switch for each page of the bar.

use super::{Item, Keys, PAGES_CARD};
use crate::app::page_bar::PagesMsg;
use crate::app::{App, Msg};
use crate::page_bar::Page;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};

const ROW: f32 = 40.0;
const HINT_WIDTH: f32 = 440.0;
const HINT: &str =
    "Choose the pages in the bar. A hidden page keeps everything it has and keeps working. \
                    Find it under More or with search (Ctrl+K).";

fn head<'a>(look: &Look) -> Item<'a> {
    let show_all = Msg::Pages(PagesMsg::ShowAll);
    let words = column![
        ui::t(look, Role::CardTitle, "Pages"),
        container(ui::tc(look, Role::Secondary, Ink::Text2, HINT)).max_width(HINT_WIDTH),
    ]
    .spacing(2);
    let button = ui::btn(look, Kind::Ghost, "Show all")
        .size(ui::Size::Sm)
        .on_press(show_all.clone());
    let face =
        container(row![container(words).width(Length::Fill), button].spacing(ui::tokens::SP4))
            .id(iced::widget::Id::new(PAGES_CARD))
            .padding(Padding::from([ui::tokens::SP3, ui::tokens::SP4]));
    Item::new(
        format!("Pages Show all {HINT}"),
        face,
        Keys::press(Some(show_all)),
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
            ui::icon_sized(page.icon(), ui::tokens::ICON_MD, look.p.text2),
            container(ui::line(look, Role::Body, Ink::Text, page.label())).width(Length::Fill),
            end,
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Vertical::Center),
    )
    .height(Length::Fixed(ROW))
    .align_y(Vertical::Center)
    .padding(Padding::from([0.0, ui::tokens::SP4]));
    Item::new(format!("Pages {}", page.label()), face, Keys::press(press))
}

pub(super) fn card<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let mut items = vec![head(look)];
    items.extend(Page::ALL.into_iter().map(|page| page_row(app, look, page)));
    items
}
