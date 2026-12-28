//! The approved mockup beside the built screen: slide or side by side, the places that differ, and what goes back.

use crate::app::turns::{MarkupMsg, MockupMsg, TurnMsg};
use crate::app::{App, Msg};
use crate::markup::Which;
use crate::mockup::{self, By, Compared, Mockup};
use crate::tried::{CompareView, Tried};
use crate::ui::mockup::{Mark, Over};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, SegStyle};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length, Size};

const WIDE: f32 = 1120.0;
/// Narrower than this, the list goes under the pictures.
const BESIDE: f32 = 720.0;
/// The pictures' share of the width beside the list.
const SHARE: f32 = 2.2 / 3.2;
const SLIDE_TALL: f32 = 400.0;
const SIDE_TALL: f32 = 250.0;
/// The dialog without its pictures.
const AROUND: f32 = 220.0;

fn send(message: MockupMsg) -> Msg {
    Msg::Turn(TurnMsg::Mockup(message))
}

/// The box of a picture of `ratio` that fits `width` and `tall`.
fn fitted(ratio: f32, width: f32, tall: f32) -> Size {
    let ratio = ratio.max(0.01);
    if width * ratio <= tall {
        Size::new(width, width * ratio)
    } else {
        Size::new(tall / ratio, tall)
    }
}

fn marks(compared: &Compared) -> Vec<Mark> {
    let (width, height) = (compared.width as f32, compared.height as f32);
    compared
        .places
        .iter()
        .enumerate()
        .filter(|(_, place)| place.ticked)
        .map(|(at, place)| Mark {
            number: at + 1,
            part: [
                place.area.x as f32 / width,
                place.area.y as f32 / height,
                place.area.w as f32 / width,
                place.area.h as f32 / height,
            ],
        })
        .collect()
}

pub(in crate::view) fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (view, tried) = app.turns.tries.compared()?;
    let held = tried.mockup.as_ref()?;
    let width = WIDE.min(app.window.width - 2.0 * ui::tokens::SP4);
    let inner = width - 2.0 * ui::tokens::SP6;
    let beside = inner >= BESIDE;
    let room = if beside {
        (inner - ui::tokens::SP4) * SHARE
    } else {
        inner
    };
    let tall = (app.window.height - AROUND).max(160.0);
    let pictures = pictures(look, view, tried, held, room, tall);
    let list = list(look, view, held, tall.min(SLIDE_TALL));
    let middle: Element<'a, Msg> = if beside {
        row![
            container(pictures).width(Length::Fixed(room)),
            container(list).width(Length::Fill)
        ]
        .spacing(ui::tokens::SP4)
        .into()
    } else {
        column![pictures, list].spacing(ui::tokens::SP4).into()
    };
    let body = column![
        head(look, view, tried),
        middle,
        actions(look, view, held, beside)
    ]
    .spacing(ui::tokens::SP4);
    let most = app.window.height - 2.0 * (ui::tokens::SP4 + ui::tokens::SP6);
    Some(ui::dialog_layer_closing(
        look,
        ui::dialog_card(look, width, ui::scroll_fit(look, body, most)),
        send(MockupMsg::Close),
    ))
}

fn head<'a>(look: &Look, view: &CompareView, tried: &Tried) -> Element<'a, Msg> {
    let ways = ui::segmented(
        look,
        SegStyle::Soft,
        false,
        vec![
            ui::segment("Slide", !view.side, send(MockupMsg::Side(false))),
            ui::segment("Side by side", view.side, send(MockupMsg::Side(true))),
        ],
    );
    let close = ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        Some(send(MockupMsg::Close)),
    );
    row![
        ui::tc(look, Role::DialogTitle, Ink::Text, tried.title.clone()).width(Length::Fill),
        ways,
        close,
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center)
    .into()
}

fn age(at: i64) -> String {
    let ms = chrono::Utc::now().timestamp_millis().saturating_sub(at);
    crate::live_info::age(u64::try_from(ms).unwrap_or(0))
}

fn pictures<'a>(
    look: &Look,
    view: &CompareView,
    tried: &Tried,
    held: &Mockup,
    room: f32,
    tall: f32,
) -> Element<'a, Msg> {
    if view.side {
        return side(look, tried, held, room, tall.min(SIDE_TALL));
    }
    let found = held.found();
    let over = found.map(|compared| Over {
        mockup: compared.mockup.clone(),
        at: view.at,
        on_slide: |at| send(MockupMsg::Slide(at)),
    });
    let size = fitted(tried.after.ratio, room, tall.min(SLIDE_TALL));
    let built = tried.after.full.clone();
    let marks = found.map(marks).unwrap_or_default();
    container(ui::mockup::compare(look, built, over, marks, size))
        .center_x(Length::Fill)
        .into()
}

fn side<'a>(look: &Look, tried: &Tried, held: &Mockup, room: f32, tall: f32) -> Element<'a, Msg> {
    let each = (room - ui::tokens::SP3) / 2.0;
    let found = held.found();
    // Once compared, the mockup has the built picture's size.
    let (approved, ratio) = match found {
        Some(compared) => (compared.mockup.clone(), tried.after.ratio),
        None => (held.shot.full.clone(), held.shot.ratio),
    };
    let row_tall = fitted(ratio.max(tried.after.ratio), each, tall).height;
    let one = |picture, marks, ratio, label: &'static str, words: String| {
        let size = fitted(ratio, each, tall);
        let caption = row![
            ui::line(look, Role::CardTitle, Ink::Text, label),
            ui::tc(look, Role::Secondary, Ink::Text3, words).width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
        column![
            container(ui::mockup::compare(look, picture, None, marks, size))
                .center_x(Length::Fill)
                .center_y(Length::Fixed(row_tall)),
            caption,
        ]
        .spacing(ui::tokens::SP2)
        .width(Length::Fixed(each))
    };
    let mockup = format!("approved by you {} ago", age(held.at));
    let built = format!("by the agent, {} ago", age(tried.at));
    let marks = found.map(marks).unwrap_or_default();
    row![
        one(approved, Vec::new(), ratio, "Mockup", mockup),
        one(
            tried.after.full.clone(),
            marks,
            tried.after.ratio,
            "Built",
            built
        ),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn counted(places: usize) -> String {
    match places {
        0 => "No places differ".to_owned(),
        1 => "1 place differs".to_owned(),
        n => format!("{n} places differ"),
    }
}

fn list<'a>(look: &Look, view: &CompareView, held: &Mockup, tall: f32) -> Element<'a, Msg> {
    let compared = match &held.compared {
        Some(Ok(compared)) => compared,
        Some(Err(why)) => return ui::tc(look, Role::Body, Ink::Danger, why.clone()).into(),
        None => {
            return ui::tc(
                look,
                Role::Body,
                Ink::Text2,
                "Looking for the places that differ",
            )
            .into()
        }
    };
    let rows = (0..compared.places.len()).map(|at| place(look, view, compared, at));
    let mut list = column![ui::line(
        look,
        Role::CardTitle,
        Ink::Text,
        counted(compared.places.len())
    )]
    .spacing(ui::tokens::SP2);
    if compared.shapes_differ {
        list = list.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Needs,
            "The two pictures have different shapes, so some places may be wrong.",
        ));
    }
    let list = list.extend(rows).push(ui::tc(
        look,
        Role::Secondary,
        Ink::Text3,
        "Tick what should change. Colours, text and spacing inside 2 pixels are ignored.",
    ));
    ui::scroll_fit(look, list, tall)
}

/// One place: its box ticks it, its name can be rewritten.
fn place<'a>(look: &Look, view: &CompareView, compared: &Compared, at: usize) -> Element<'a, Msg> {
    let Some(place) = compared.places.get(at) else {
        return Space::new().into();
    };
    let tick = ui::press::press(ui::factory::tick(look, place.ticked))
        .padding(0.0)
        .on_press(send(MockupMsg::Tick(at)))
        .lit(look);
    let name: Element<'a, Msg> = match &view.renaming {
        Some((renaming, words)) if *renaming == at => {
            ui::field(look, "Name this place", words.clone())
                .on_input(|words| send(MockupMsg::Name(words)))
                .on_submit(send(MockupMsg::Named))
                .into()
        }
        _ => {
            let called = mockup::called(compared, at);
            let words = match place.name {
                Some(_) => format!("{}. {called}", at + 1),
                None => called,
            };
            let mut lines = Column::new().push(ui::tc(look, Role::Body, Ink::Text, words));
            if matches!(place.name, Some((_, By::Agent))) {
                let whose = ui::line(look, Role::Caption, Ink::Text3, "The agent's words");
                lines = lines.push(whose);
            }
            let press = ui::press::press(lines.width(Length::Fill))
                .padding(0.0)
                .width(Length::Fill)
                .on_press(send(MockupMsg::Rename(at)))
                .lit(look);
            ui::tip_on(look, press, "Rename")
        }
    };
    let fill = place.ticked.then_some(look.accent_soft);
    let words = row![tick, name].spacing(ui::tokens::SP3);
    ui::fills::on_fill(words, fill, ui::tokens::R_TILE)
        .padding([ui::tokens::SP2, ui::tokens::SP3])
        .width(Length::Fill)
        .into()
}

fn actions<'a>(look: &Look, view: &CompareView, held: &Mockup, one_row: bool) -> Element<'a, Msg> {
    let ticked = held
        .found()
        .map(|c| c.places.iter().filter(|p| p.ticked).count());
    let mut actions = iced::widget::Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let right = |label| ui::btn(look, Kind::Default, label).on_press(send(MockupMsg::Right));
    match ticked {
        Some(0) | None => {
            let only = ui::btn(look, Kind::Primary, "Looks right");
            actions = actions.push(only.on_press(send(MockupMsg::Right)));
        }
        Some(n) => {
            let things = if n == 1 { "thing" } else { "things" };
            let back = ui::btn(look, Kind::Primary, format!("Send back {n} {things}"));
            actions = actions
                .push(back.on_press(send(MockupMsg::SendBack)))
                .push(right("Looks right anyway"));
        }
    }
    let draw = MarkupMsg::Open(view.session, view.title.clone(), Which::Built);
    let draw = ui::btn(look, Kind::Ghost, "Draw on it").on_press(Msg::Turn(TurnMsg::Markup(draw)));
    let another = ui::btn(look, Kind::Ghost, "Use another mockup")
        .on_press(send(MockupMsg::Pick(view.session, view.title.clone())));
    let more = row![draw, another].spacing(ui::tokens::SP2);
    // A filling space inside a wrapping row would always break the line.
    if one_row {
        return row![actions, Space::new().width(Length::Fill), more].into();
    }
    column![actions.wrap(), more]
        .spacing(ui::tokens::SP2)
        .into()
}
