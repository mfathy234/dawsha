//! A picture card of one member of the Lantern family for Settings: its light, a little side column, a page that
//! needs the person and two limits, in its own colours, over its name.

use super::ambient::{light, Mood, Scene};
use super::blocks::swatch;
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{plain, tc, Role};
use crate::theme::Palette;
use iced::alignment::Vertical;
use iced::widget::{button, column, container, responsive, row, stack, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

const PICTURE_H: f32 = 200.0;
const R_PICTURE: f32 = 12.0;
const R_PART: f32 = 8.0;
/// The side column beside a wide and a narrow picture.
const SIDE: (f32, f32) = (92.0, 56.0);
/// The narrowest picture that keeps its side column, and the narrowest that keeps its limits.
const WITH_SIDE: f32 = 230.0;
const WITH_LIMITS: f32 = 170.0;
const WIDE_CARD: f32 = 420.0;
const NAME_LINE: f32 = 24.0;
const TAG_LINE: f32 = 20.0;

fn filled(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

fn side<'a, M: 'a>(look: &Look, width: f32) -> Element<'a, M> {
    let quiet = alpha(look.p.text, 10.0);
    let bar = |color: Color, height: f32| swatch::<M>(color, width, height, 7.0);
    column![
        bar(look.p.accent, 14.0),
        bar(quiet, 10.0),
        bar(look.accent_soft, 10.0),
        bar(quiet, 10.0),
        bar(quiet, 10.0)
    ]
    .spacing(SP2)
    .into()
}

fn limit<'a, M: 'a>(look: &Look, share: u16) -> Element<'a, M> {
    let (fill, bar) = (look.fill_neutral, look.p.accent);
    let meter = row![
        container(Space::new())
            .width(Length::FillPortion(share))
            .height(5.0)
            .style(move |_| filled(bar, 3.0)),
        Space::new().width(Length::FillPortion(100 - share))
    ];
    let body = column![
        tc(look, Role::DialogTitle, Ink::Text, format!("{share}%")),
        Space::new().height(Length::Fill),
        meter
    ];
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10.0)
        .style(move |_| filled(fill, R_PART))
        .into()
}

fn page<'a, M: 'a>(look: &Look, limits: bool) -> Element<'a, M> {
    let (card, soft) = (look.card_fill(), look.needs_soft);
    let asks = container(tc(
        look,
        Role::Secondary,
        Ink::Needs,
        "Asks to run a command",
    ))
    .width(Length::Fill)
    .padding(Padding::from([6.0, 10.0]))
    .style(move |_| filled(soft, R_PART));
    let mut body = column![tc(look, Role::PageTitle, Ink::Text, "1 needs you"), asks]
        .spacing(10.0)
        .height(Length::Fill);
    if limits {
        body = body.push(
            row![limit(look, 38), limit(look, 12)]
                .spacing(10.0)
                .height(Length::Fill),
        );
    }
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([14.0, 16.0]))
        .clip(true)
        .style(move |_| filled(card, 10.0))
        .into()
}

/// The side column, where there is room for it, beside the page.
fn parts<'a, M: 'a>(look: &Look, width: f32) -> Element<'a, M> {
    let mut all = row![].spacing(10.0);
    if width >= WITH_SIDE {
        let column = if width >= WIDE_CARD { SIDE.0 } else { SIDE.1 };
        all = all.push(side(look, column));
    }
    container(all.push(page(look, width >= WITH_LIMITS)))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(SP3)
        .clip(true)
        .into()
}

fn picture<'a, M: 'a>(theme: Palette) -> Element<'a, M> {
    let look = Look::new(theme);
    let fitted = responsive(move |size| {
        // In the picture's own handwriting, or in print, whatever the window is written in.
        super::paper::written_as(look.stuff, || parts(&look, size.width))
    });
    let base = look.p.bg;
    let picture: Element<'a, M> = if look.lit() {
        let scene = Scene {
            home: true,
            mood: Mood::Calm,
        };
        stack![light(&look, scene, R_PICTURE), fitted].into()
    } else {
        container(fitted)
            .style(move |_| filled(base, R_PICTURE))
            .into()
    };
    container(super::surface::shaped(look.stuff, picture))
        .width(Length::Fill)
        .height(Length::Fixed(PICTURE_H))
        .into()
}

/// The card of a member: `theme` is the palette it pictures, `look` the window's own, `width` the card's.
pub fn family_card<'a, M: Clone + 'a>(
    look: &Look,
    theme: Palette,
    (name, tagline): (&'static str, &'static str),
    chosen: bool,
    width: f32,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    // A narrow card keeps room for two lines, so the cards of a row end level.
    let lines = if width >= WIDE_CARD { 1.0 } else { 2.0 };
    let words = column![
        plain(Role::DialogTitle, name),
        tc(&look, Role::Body, Ink::Text3, tagline)
    ]
    .width(Length::Fill)
    .height(Length::Fixed(NAME_LINE + TAG_LINE * lines));
    let mut foot = row![words].spacing(SP2).align_y(Vertical::Center);
    if chosen {
        foot = foot.push(super::icon_sized(
            super::icons::CIRCLE_CHECK,
            ICON_MD,
            look.accent_ink,
        ));
    }
    let body = column![picture(theme), foot].spacing(SP3);
    super::press::press(body)
        .width(Length::Fill)
        .padding(SP3)
        .on_press(on_press)
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let fill = match (chosen, hovered) {
                (true, _) => look.accent_soft,
                (false, true) => super::look::mix(look.p.text, look.p.raised, 6.0),
                (false, false) => look.p.raised,
            };
            button::Style {
                background: Some(Background::Color(fill)),
                text_color: look.p.text,
                border: Border {
                    radius: R_CARD.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
}
