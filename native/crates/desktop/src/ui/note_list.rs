//! The pieces of the Notifications panel: its surface, a list as tall as its entries, and one entry's row.

use super::icons::{self, Icon};
use super::inventory::{count_chip, section_mark};
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{clamp_lines, line, ltr, tc, text_width, Role};
use iced::widget::{column, container, row, scrollable, Space};
use iced::{Alignment, Background, Element, Length, Padding};
use std::cell::RefCell;
use std::collections::HashMap;

const WIDTH: f32 = 400.0;
/// The tallest the panel gets before its list scrolls.
const MAX_HEIGHT: f32 = 620.0;
/// The room of the unread dot, kept for read entries too so that words never shift.
const DOT: f32 = 8.0;
const MARK: f32 = 26.0;
/// What is left of the panel for an entry's words: the list's and the row's padding, the dot, the mark, the
/// chevron and the gaps between them, and a little room, since words are drawn slightly wider than measured.
const WORDS: f32 = WIDTH - 6.0 * SP2 - DOT - MARK - ICON_SM - 3.0 * SP2;
/// The most cut titles remembered; all are forgotten when there is no room for another.
const REMEMBERED: usize = 512;

/// One entry of the list.
pub struct Note<'w> {
    pub id: i64,
    pub icon: Icon,
    pub ink: Ink,
    pub title: &'w str,
    pub detail: String,
    pub times: usize,
    pub unread: bool,
    /// A message the app wrote about itself, which steps back once read.
    pub quiet: bool,
    pub compact: bool,
}

/// The panel around `parts`, no taller than its content and the most it may be.
pub fn panel<'a, M: 'a>(look: &Look, parts: Vec<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(column(parts))
        .width(Length::Fixed(WIDTH))
        .max_height(MAX_HEIGHT)
        .padding(SP_H)
        .clip(true)
        .style(move |_| super::card::overlay_style(&look, R_POP))
        .into()
}

/// The entries, scrolling once they are taller than the room left in the panel.
pub fn list<'a, M: 'a>(look: &Look, entries: Vec<Element<'a, M>>) -> Element<'a, M> {
    let bar = scrollable::Scrollbar::new().width(SP1).scroller_width(SP1);
    let content = column(entries).spacing(SP_H).padding(Padding {
        top: 0.0,
        ..Padding::from(SP2)
    });
    super::layout::themed(
        look,
        scrollable(content)
            .direction(scrollable::Direction::Vertical(bar))
            .height(Length::Shrink),
    )
    .into()
}

/// `title` in at most two lines. Measuring a long one costs, so what was cut is remembered.
fn cut(title: &str, role: Role) -> String {
    thread_local! {
        static CUT: RefCell<HashMap<(String, bool), String>> = RefCell::default();
    }
    let flat = ltr(&title.replace(['\r', '\n'], " "));
    if text_width(&flat, role, None) <= WORDS {
        return flat;
    }
    let key = (flat, role == Role::Label);
    CUT.with_borrow_mut(|cache| {
        if let Some(found) = cache.get(&key) {
            return found.clone();
        }
        if cache.len() >= REMEMBERED {
            cache.clear();
        }
        let shown = clamp_lines(&key.0, role, WORDS, 2);
        cache.insert(key, shown.clone());
        shown
    })
}

fn dot<'a, M: 'a>(look: &Look, unread: bool) -> Element<'a, M> {
    let fill = unread.then(|| Background::Color(look.ink(Ink::Accent)));
    container(Space::new())
        .width(Length::Fixed(DOT))
        .height(Length::Fixed(DOT))
        .style(move |_| container::Style {
            background: fill,
            border: iced::border::rounded(R_PILL),
            ..container::Style::default()
        })
        .into()
}

/// The row of one entry. All of it is the target when it can be pressed, and a chevron shows under the pointer.
pub fn note<'a, M: Clone + 'a>(look: &Look, note: Note<'_>, on_press: Option<M>) -> Element<'a, M> {
    let look = *look;
    let role = if note.unread { Role::Label } else { Role::Body };
    let ink = if note.quiet && !note.unread {
        Ink::Text2
    } else {
        Ink::Text
    };
    let mut detail = row![line(&look, Role::Secondary, Ink::Text3, note.detail)]
        .spacing(SP2)
        .align_y(Alignment::Center);
    if note.times > 1 {
        detail = detail.push(count_chip(&look, format!("×{}", note.times)));
    }
    let words = column![
        tc(&look, role, ink, cut(note.title, role)),
        container(detail).clip(true),
    ]
    .spacing(SP_H);
    // The dot and the mark stand level with the first line of the title.
    let first_line = Length::Fixed(MARK);
    let content = row![
        container(dot(&look, note.unread)).center_y(first_line),
        section_mark(&look, note.icon, note.ink, note.quiet),
        container(words).width(Length::Fill).clip(true),
        Space::new().width(Length::Fixed(ICON_SM)),
    ]
    .spacing(SP2);
    let pressable = on_press.is_some();
    let pad = if note.compact { SP1 } else { SP2 };
    let face = super::press::press(content)
        .menu_row()
        .key(note.id)
        .width(Length::Fill)
        .padding(Padding::from([pad, SP2]))
        .on_press_maybe(on_press)
        .style(move |_, status| super::menu::item_style(&look, false, status));
    if !pressable {
        return face.into();
    }
    let chevron = container(super::icon_sized(
        icons::CHEVRON_RIGHT,
        ICON_SM,
        look.p.text3,
    ))
    .align_right(Length::Fill)
    .center_y(Length::Fill)
    .padding(Padding::ZERO.right(SP2));
    iced::widget::hover(face, chevron)
}
