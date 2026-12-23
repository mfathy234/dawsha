//! The facts on a Board row's second line: the provider's square, the one chip, plain words and the linked work,
//! on one line that cuts its longest words first.

use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{fit_width, font_for, line, text_width, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

const LINE: f32 = 20.0;
const META_GAP: f32 = 6.0;
const PROVIDER: f32 = 16.0;
const WORK_MARK: f32 = 7.0;
/// A cut part narrower than this says nothing.
const STUB: f32 = 72.0;

/// The kind of story or task, which colours its little square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkMark {
    Story,
    Bug,
    Task,
    Other,
}

/// One fact on a row's second line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetaPart {
    /// The provider's small square: "A" for Azure DevOps, "G" for GitHub.
    Provider {
        github: bool,
    },
    /// The one chip a row may have.
    Chip(String),
    Text(String),
    Work(WorkMark, String),
}

/// The width a part asks for, and whether it may be cut.
fn basis(part: &MetaPart) -> (f32, bool) {
    let width = |words: &str| text_width(words, Role::Secondary, None).ceil();
    match part {
        MetaPart::Provider { .. } => (PROVIDER, false),
        MetaPart::Chip(words) => (width(words) + 18.0, false),
        MetaPart::Text(words) => (width(words), true),
        MetaPart::Work(_, words) => (width(words) + WORK_MARK + 5.0, true),
    }
}

/// A dot stands between two parts, except right after the chip or the provider square.
fn dotted(before: Option<&MetaPart>) -> bool {
    matches!(before, Some(MetaPart::Text(_) | MetaPart::Work(..)))
}

/// How many parts a line `width` wide shows: the last ones leave before any is cut down to a stub.
fn shown(parts: &[MetaPart], width: f32) -> usize {
    let mut count = parts.len();
    while count > 1 && widest_fit(&parts[..count], width) < STUB {
        count -= 1;
    }
    count
}

/// The widest a cuttable part may be so the line fits `width`: the longest words give way first, so numbers and
/// short names stay whole while there is room.
fn widest_fit(parts: &[MetaPart], width: f32) -> f32 {
    let dot = text_width("·", Role::Secondary, None).ceil();
    let mut fixed = 0.0;
    let mut cuttable = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let (basis, cut) = basis(part);
        if cut {
            cuttable.push(basis);
        } else {
            fixed += basis;
        }
        if index > 0 {
            fixed += META_GAP;
            if dotted(parts.get(index - 1)) {
                fixed += dot + META_GAP;
            }
        }
    }
    cuttable.sort_by(f32::total_cmp);
    let mut room = (width - fixed).max(0.0);
    let mut left = cuttable.len();
    for basis in cuttable {
        let share = room / left.max(1) as f32;
        if basis > share {
            return share;
        }
        room -= basis;
        left -= 1;
    }
    f32::INFINITY
}

fn square<'a, M: 'a>(color: Color, side: f32, radius: f32) -> container::Container<'a, M> {
    container(Space::new())
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
}

fn provider_mark<'a, M: 'a>(look: &Look, github: bool) -> Element<'a, M> {
    let (fill, ink, letter) = if github {
        (look.p.text, look.p.bg, "G")
    } else {
        (Color::from_rgb8(0x2a, 0x6f, 0xdb), Color::WHITE, "A")
    };
    let letter = line(look, Role::Caption, Ink::Text, letter)
        .size(9)
        .font(super::fonts::ui_semi())
        .color(ink);
    container(letter)
        .center_x(Length::Fixed(PROVIDER))
        .center_y(Length::Fixed(PROVIDER))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_MICRO.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn chip_mark<'a, M: 'a>(look: &Look, words: String) -> Element<'a, M> {
    let fill = look.needs_soft;
    container(
        line(look, Role::Secondary, Ink::Needs, words.clone())
            .font(font_for(&words, super::fonts::ui_medium())),
    )
    .height(Length::Fixed(LINE))
    .padding(Padding::from([0.0, 9.0]))
    .align_y(Vertical::Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: R_PILL.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

fn work_color(look: &Look, mark: WorkMark) -> Color {
    match mark {
        WorkMark::Story => Color::from_rgb8(0x5b, 0x8d, 0xef),
        WorkMark::Bug => Color::from_rgb8(0xe5, 0x60, 0x4d),
        WorkMark::Task => Color::from_rgb8(0xe0, 0xa0, 0x30),
        WorkMark::Other => look.p.text3,
    }
}

fn meta_part<'a, M: 'a>(look: &Look, part: &MetaPart, widest: f32) -> Element<'a, M> {
    let (basis, _) = basis(part);
    let cut = |words: &str, width: f32| {
        if basis > widest {
            fit_width(words, width, Role::Secondary, None)
        } else {
            words.to_string()
        }
    };
    match part {
        MetaPart::Provider { github } => provider_mark(look, *github),
        MetaPart::Chip(words) => chip_mark(look, words.clone()),
        MetaPart::Text(words) => line(look, Role::Secondary, Ink::Text3, cut(words, widest)).into(),
        MetaPart::Work(mark, words) => {
            let width = (widest - WORK_MARK - 5.0).max(0.0);
            row![
                square(work_color(look, *mark), WORK_MARK, 2.0),
                line(look, Role::Secondary, Ink::Text3, cut(words, width))
            ]
            .spacing(5)
            .align_y(Vertical::Center)
            .into()
        }
    }
}

pub(super) fn meta_line<'a, M: 'a>(look: &Look, parts: Vec<MetaPart>) -> Element<'a, M> {
    let look = *look;
    iced::widget::responsive(move |size| {
        let parts = &parts[..shown(&parts, size.width)];
        let widest = widest_fit(parts, size.width);
        let mut out = row![]
            .spacing(META_GAP)
            .height(Length::Fixed(LINE))
            .align_y(Vertical::Center);
        for (index, part) in parts.iter().enumerate() {
            if dotted(index.checked_sub(1).and_then(|at| parts.get(at))) {
                let dot = alpha(look.p.text3, 60.0);
                out = out.push(line(&look, Role::Secondary, Ink::Text3, "·").color(dot));
            }
            out = out.push(meta_part(&look, part, widest));
        }
        container(out).width(Length::Fill).clip(true).into()
    })
    .height(Length::Fixed(LINE))
    .into()
}
