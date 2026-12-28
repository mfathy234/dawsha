//! The news as it is shown: the count of running workers, the list behind it and the pill, above the companion
//! or under the top bar.

use crate::app::news::{Face, NewsMsg, Row};
use crate::app::{App, Msg};
use crate::news::{together, Kind, News, Open, Place};
use crate::theme::Palette;
use crate::ui::beat::beating_dot;
use crate::ui::island::{island, Anchor};
use crate::ui::island_ring::{ring, share_ring};
use crate::ui::slide_in::slide_in;
use crate::ui::{self, tokens::*, Ink, Look, Role};
use dawsha_models::Maker;
use iced::widget::{column, container, mouse_area, row, text, Column, Row as Line, Space};
use iced::{Alignment, Color, Element, Length, Padding, Point, Rectangle};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

const JOB_WIDTH: f32 = 440.0;
const LIST_WIDTH: f32 = 400.0;
const TILE: f32 = 28.0;
const TILE_SMALL: f32 = 24.0;
/// How long after the badge before it each badge of a merged pill sets off.
const BADGE_APART: Duration = Duration::from_millis(80);
/// Where the pill hangs from the top of the window.
const TOP: f32 = 6.0;

fn send(message: NewsMsg) -> Msg {
    Msg::News(message)
}

/// The layer of the news; `pet` says whether the companion floats on this screen.
pub(super) fn layer(app: &App, p: Palette, pet: bool) -> Element<'static, Msg> {
    let leaving = app
        .news
        .gone
        .as_ref()
        .filter(|(_, since)| crate::ui::motion::moving(*since, crate::ui::motion::LEAVE));
    let shown = app
        .news
        .face
        .as_ref()
        .map(|face| (face, None))
        .or_else(|| leaving.map(|(face, since)| (face, Some(*since))));
    let Some((face, since)) = shown else {
        return Space::new().into();
    };
    let look = Look::new(p);
    let beside = pet && app.settings.news.place == Place::Companion;
    let anchor = if beside {
        Anchor::Over(pet_room(app))
    } else {
        Anchor::Top(Point::new(app.window.width / 2.0, TOP))
    };
    let close =
        (matches!(face, Face::List(..)) && since.is_none()).then(|| send(NewsMsg::List(false)));
    let pill = island(
        &look,
        anchor,
        content(app, &look, face, beside),
        key(face),
        |over| send(NewsMsg::Hover(over)),
    )
    .leaving(since)
    .on_outside(close);
    if beside {
        super::pip_follow::follow(app, pill.into())
    } else {
        pill.into()
    }
}

/// The companion and the focus countdown over it.
fn pet_room(app: &App) -> Rectangle {
    let size = crate::app::pip_seat::size(app);
    let (left, mut top) = crate::app::pip_place(app, std::time::Instant::now());
    let mut height = size;
    if app.settings.pip.focus_until > 0 {
        top -= super::FOCUS_CHIP.1;
        height += super::FOCUS_CHIP.1;
    }
    Rectangle {
        x: left,
        y: top,
        width: size,
        height,
    }
}

fn key(face: &Face) -> u64 {
    let mut hasher = DefaultHasher::new();
    match face {
        Face::Count(_) => 0_u8.hash(&mut hasher),
        Face::List(..) => 1_u8.hash(&mut hasher),
        Face::Pill(items) => {
            for item in items {
                item.key.hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

/// How many characters of a line fit this window.
fn letters(app: &App) -> usize {
    (((app.window.width - 220.0) / 7.5) as usize).clamp(16, 60)
}

fn content(app: &App, look: &Look, face: &Face, beside: bool) -> Element<'static, Msg> {
    match face {
        Face::Count(running) => count(look, *running, beside),
        Face::List(rows, more) => list(app, look, rows, *more),
        Face::Pill(items) => match items.as_slice() {
            [one] => single(app, look, one, key(face)),
            many => several(app, look, many, key(face)),
        },
    }
}

fn count(look: &Look, running: usize, beside: bool) -> Element<'static, Msg> {
    let words = if beside {
        running.to_string()
    } else {
        format!("{running} working")
    };
    let height = if beside { 26.0 } else { 32.0 };
    let inside = row![
        ui::spinner::working(look),
        ui::line(look, Role::CardTitle, Ink::Text, words)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    mouse_area(
        container(inside)
            .height(height)
            .align_y(Alignment::Center)
            .padding(Padding {
                left: 8.0,
                right: 10.0,
                ..Padding::ZERO
            }),
    )
    .on_press(send(NewsMsg::List(true)))
    .interaction(iced::mouse::Interaction::Pointer)
    .into()
}

fn tile(app: &App, maker: Maker, side: f32) -> Element<'static, Msg> {
    let (letter, fill, ink) = crate::theme::maker_mark(maker, app.settings.theme);
    container(text(letter).size(13).font(ui::fonts::ui_semi()).color(ink))
        .center(Length::Fixed(side))
        .style(move |_| filled(fill, side * 0.29))
        .into()
}

fn filled(fill: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(fill.into()),
        border: iced::Border {
            radius: radius.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    }
}

fn words(app: &App, look: &Look, title: &str, line: &str) -> Column<'static, Msg> {
    let most = letters(app);
    let mut words = column![ui::line(
        look,
        Role::CardTitle,
        Ink::Text,
        ui::fit_text(title, most)
    )];
    if !line.is_empty() {
        words = words.push(ui::line(
            look,
            Role::Secondary,
            Ink::Text2,
            ui::fit_text(line, most),
        ));
    }
    words
}

fn finished_ring(look: &Look, key: u64) -> Element<'static, Msg> {
    ring(TILE, look.p.accent, look.line, false, key)
}

/// The row of a pill: what leads it, its words and what ends it.
fn message(
    lead: Option<Element<'static, Msg>>,
    words: Column<'static, Msg>,
    end: Element<'static, Msg>,
) -> Element<'static, Msg> {
    let mut line = Line::new().spacing(SP3).align_y(Alignment::Center);
    if let Some(lead) = lead {
        line = line.push(lead);
    }
    container(line.push(words).push(end))
        .padding(Padding {
            top: 10.0,
            right: 18.0,
            bottom: 10.0,
            left: 12.0,
        })
        .into()
}

fn press_btn(
    look: &Look,
    label: &str,
    main: bool,
    item: &News,
    target: Open,
) -> Element<'static, Msg> {
    let kind = if main {
        ui::Kind::Primary
    } else {
        ui::Kind::Default
    };
    ui::btn(look, kind, label.to_string())
        .size(ui::Size::Sm)
        .on_press(send(NewsMsg::Press(target, item.key.clone())))
        .into()
}

fn single(app: &App, look: &Look, item: &News, key: u64) -> Element<'static, Msg> {
    let said = words(app, look, &item.title(), &item.line);
    let open = |label: &str, main: bool| press_btn(look, label, main, item, item.open.clone());
    match item.kind {
        Kind::Done => {
            let lead = item.maker.map(|maker| tile(app, maker, TILE));
            message(lead, said, finished_ring(look, key))
        }
        Kind::Job => job(app, look, item, key),
        Kind::Ask => {
            let lead = container(beating_dot(look.needs_ink))
                .padding([0.0, 1.0])
                .into();
            message(Some(lead), said, open("Open", true))
        }
        Kind::Failed => {
            let lead = ring(TILE, look.p.err, look.line, true, key);
            message(Some(lead), said, open("Open", false))
        }
        Kind::Release => message(
            Some(finished_ring(look, key)),
            said,
            open("See release", false),
        ),
    }
}

/// The whole job, with the next step.
fn job(app: &App, look: &Look, item: &News, key: u64) -> Element<'static, Msg> {
    let label = match item.open {
        Open::Run(_) => "Open run",
        Open::Session(_) => "Open session",
        _ => "Open",
    };
    let said = words(app, look, &item.title(), &item.line)
        .push(Space::new().height(SP3))
        .push(
            Line::new()
                .spacing(SP2)
                .push(press_btn(look, label, true, item, item.open.clone()))
                .extend(review(app, look, item)),
        );
    let body = row![finished_ring(look, key), said.width(Length::Fill)].spacing(14);
    container(body)
        .padding(Padding {
            top: 16.0,
            right: 18.0,
            bottom: 16.0,
            left: 16.0,
        })
        .width(JOB_WIDTH.min(app.window.width - 24.0))
        .into()
}

/// "Review N files" for a session whose folder has changed files.
fn review(app: &App, look: &Look, item: &News) -> Option<Element<'static, Msg>> {
    let Open::Session(session) = item.open else {
        return None;
    };
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session.0 == session)?;
    let label = match super::pane_words::changed_files(app, pane) {
        0 => return None,
        1 => "Review 1 file".to_string(),
        many => format!("Review {many} files"),
    };
    Some(press_btn(look, &label, false, item, Open::Changes(session)))
}

fn several(app: &App, look: &Look, items: &[News], key: u64) -> Element<'static, Msg> {
    let (title, line) = together(items);
    let pop = look.p.pop;
    let pile = items
        .iter()
        .filter_map(|item| item.maker)
        .take(3)
        .zip(0_u32..)
        .fold(Line::new().spacing(-11.0), |pile, (maker, at)| {
            let badge = container(tile(app, maker, TILE))
                .padding(2)
                .style(move |_| filled(pop, TILE * 0.29 + 2.0));
            pile.push(slide_in(badge, BADGE_APART * at, key))
        });
    message(
        Some(pile.into()),
        words(app, look, &title, &line),
        finished_ring(look, key),
    )
}

fn list(app: &App, look: &Look, rows: &[Row], more: usize) -> Element<'static, Msg> {
    let most = letters(app).min(34);
    let mut list = Column::new();
    for each in rows {
        let mark: Element<'static, Msg> = match each.progress {
            Some((done, total)) if each.running => {
                let share = done as f32 / total.max(1) as f32;
                share_ring(16.0, look.p.working, look.line, share)
            }
            None if each.running => ui::spinner::working(look),
            _ => {
                let mut row = DefaultHasher::new();
                (each.session, &each.name).hash(&mut row);
                ring(16.0, look.p.accent, look.line, false, row.finish())
            }
        };
        let face = row![
            tile(app, each.maker, TILE_SMALL),
            container(ui::line(
                look,
                Role::Body,
                Ink::Text,
                ui::fit_text(&each.name, most)
            ))
            .width(Length::Fill),
            ui::line(look, Role::Secondary, Ink::Text2, each.about.clone()),
            mark
        ]
        .spacing(SP3)
        .align_y(Alignment::Center);
        let target = each.session.map_or(Open::Nothing, Open::Session);
        list = list.push(ui::press_row(
            look,
            face,
            false,
            send(NewsMsg::Press(target, String::new())),
        ));
    }
    if more > 0 {
        let words = format!("and {more} more");
        list =
            list.push(container(ui::line(look, Role::Secondary, Ink::Text3, words)).padding(SP2));
    }
    container(list)
        .padding(10)
        .width(LIST_WIDTH.min(app.window.width - 24.0))
        .into()
}
