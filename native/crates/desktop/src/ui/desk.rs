//! A place in the flat workshop seen from above: the desk with its screen, who sits at it and their helpers.

use super::blocks::swatch;
use super::look::Look;
use super::plate::plate;
use super::tokens::{R_CONTROL, R_PILL, SP1, SP2};
use crate::frame::model::State;
use crate::workshop::Worker;
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Color, Element, Length};

const HIGH: f32 = 84.0;
const TABLE: (f32, f32) = (96.0, 28.0);
const SCREEN: (f32, f32) = (28.0, 16.0);
const STOOL: f32 = 24.0;
const HELPER: f32 = 10.0;
/// The most helpers drawn; the words beside the desk count them all.
const DOTS: usize = 3;

/// Who is at the desk: their mark, and whether they wait for the person. None leaves an empty stool.
pub struct Sitter<'a, M> {
    pub mark: Element<'a, M>,
    pub needs: bool,
}

/// The colour of a worker's screen, by how it stands.
pub fn glow(look: &Look, worker: &Worker) -> Color {
    match worker.state {
        _ if worker.limited => look.p.text3,
        State::Needs => look.p.needs,
        State::Working => look.p.working,
        State::Done => look.p.done,
        State::Idle | State::Exited => look.p.text3,
    }
}

/// The desk's top: wood, warm in every theme and darker on dark ones.
fn wood(look: &Look) -> Color {
    let oak = Color::from_rgb8(0xb0, 0x86, 0x58);
    super::look::mix(oak, look.p.bg, if look.light { 80.0 } else { 62.0 })
}

pub fn desk<'a, M: 'a>(
    look: &Look,
    screen: Color,
    sitter: Option<Sitter<'a, M>>,
    helpers: usize,
) -> Element<'a, M> {
    let screen = swatch(screen, SCREEN.0, SCREEN.1, SP1);
    let table = container(screen)
        .center_x(Length::Fixed(TABLE.0))
        .center_y(Length::Fixed(TABLE.1));
    let table = plate(table, wood(look), SP1);
    let person: Element<'a, M> = match sitter {
        Some(Sitter { mark, needs: true }) => {
            plate(container(mark).padding(SP1), look.needs_soft, R_PILL).into()
        }
        Some(Sitter { mark, .. }) => container(mark).padding(SP1).into(),
        None => container(swatch(look.fill_neutral, STOOL, STOOL, R_PILL))
            .padding(SP1)
            .into(),
    };
    let dots = (0..helpers.min(DOTS)).map(|_| swatch(look.p.working, HELPER, HELPER, R_PILL));
    let dots = iced::widget::Row::with_children(dots).spacing(SP1);
    let near = row![person, dots].spacing(SP2).align_y(Vertical::Center);
    let desk = column![table, near]
        .spacing(SP1)
        .align_x(iced::Alignment::Center);
    let floor = container(desk)
        .center_x(Length::Fill)
        .center_y(Length::Fixed(HIGH));
    plate(floor, look.p.bg, R_CONTROL).into()
}
