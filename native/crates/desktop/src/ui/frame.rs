//! The pieces of the project sidebar: the find field, its rows, project marks and the rail tile.

use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{fit_width, line, Role};
use super::{icons, tip_on};
use iced::alignment::Vertical;
use iced::widget::{container, mouse_area, responsive, row, stack, text_input, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The id of the find field, for focusing it.
pub const FIND_ID: &str = "sidebar-find";

/// A `0xrrggbb` colour.
fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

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

/// The 30 px find field: a magnifier, the text and, while empty, its shortcut.
pub fn find_field<'a, M: Clone + 'a>(
    look: &Look,
    value: &str,
    hint: impl Into<String>,
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = Role::Body.metrics();
    let input = text_input("Find a session", value)
        .id(FIND_ID)
        .on_input(on_input)
        .size(size)
        .font(font)
        .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .padding(Padding::from([(30.0 - line_px) / 2.0, 0.0]))
        .style(move |_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: look.p.text3,
            placeholder: look.p.text3,
            value: look.p.text,
            selection: alpha(look.p.accent, 35.0),
        });
    let mut content = row![
        super::icon_sized(icons::SEARCH, ICON_MD, look.p.text3),
        input
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if value.is_empty() {
        content = content.push(line(&look, Role::Caption, Ink::Text3, hint.into()));
    }
    container(content)
        .height(Length::Fixed(30.0))
        .width(Length::Fill)
        .padding(Padding::from([0.0, SP2]))
        .align_y(Vertical::Center)
        .style(move |_| filled(look.hover, R_CONTROL))
        .into()
}

/// A pressable list row of a fixed height. `indent` is the space before the content, `selected`
/// raises it; `on_context` is the right click.
pub struct RowSpec<M> {
    /// The radius of the two bottom corners, round as the block's when the row ends a tinted one.
    pub foot: f32,
    /// Height in pixels.
    pub height: f32,
    /// Space before the content.
    pub indent: f32,
    /// Raised as the current row.
    pub selected: bool,
    /// What a press sends.
    pub on_press: M,
    /// What the pointer entering sends.
    pub on_enter: M,
    /// What the pointer leaving sends.
    pub on_exit: M,
    /// What a right click sends.
    pub on_context: Option<M>,
}

/// A row with `content`, and `actions` laid over its right end.
pub fn row_shell<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    actions: Option<Element<'a, M>>,
    spec: RowSpec<M>,
) -> Element<'a, M> {
    let look = *look;
    let selected = spec.selected;
    let foot = spec.foot;
    let face = super::press::press(
        container(content)
            .height(Length::Fill)
            .width(Length::Fill)
            .align_y(Vertical::Center)
            .clip(true),
    )
    .width(Length::Fill)
    .height(Length::Fixed(spec.height))
    .padding(Padding {
        top: 0.0,
        bottom: 0.0,
        left: spec.indent,
        right: SP2,
    })
    .on_press(spec.on_press)
    .style(move |_, status| {
        let (bg, edge) = match status {
            _ if selected => (look.tab_fill, Color::TRANSPARENT),
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                (look.hover, Color::TRANSPARENT)
            }
            _ => (Color::TRANSPARENT, Color::TRANSPARENT),
        };
        iced::widget::button::Style {
            background: Some(Background::Color(bg)),
            text_color: look.p.text,
            border: Border {
                color: edge,
                width: 1.0,
                radius: iced::border::Radius::from(R_CONTROL).bottom(foot),
            },
            ..iced::widget::button::Style::default()
        }
    });
    let body: Element<'a, M> = match actions {
        None => face.into(),
        Some(actions) => {
            let tray = container(actions).style(move |_| filled(look.p.raised, R_PILL));
            stack![
                face,
                container(tray)
                    .width(Length::Fill)
                    .height(Length::Fixed(spec.height))
                    .padding(Padding::from([0.0, SP1]))
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(Vertical::Center)
            ]
            .into()
        }
    };
    let mut area = mouse_area(body)
        .on_enter(spec.on_enter)
        .on_exit(spec.on_exit);
    if let Some(context) = spec.on_context {
        area = area.on_right_press(context);
    }
    area.into()
}

/// One line cut with "…" to the room it has, with the whole text in a tooltip when cut.
pub fn cut_line<'a, M: 'a>(
    look: &Look,
    role: Role,
    ink: Ink,
    content: impl Into<String>,
) -> Element<'a, M> {
    let look = *look;
    let content = content.into();
    responsive(move |size| {
        let shown = fit_width(&content, size.width, role, None);
        let words = line(&look, role, ink, shown.clone());
        if shown == content {
            words.into()
        } else {
            tip_on(&look, words, content.clone())
        }
    })
    .height(Length::Fixed(role.metrics().1))
    .into()
}

/// A project's picture, or else its letters on a tint of its colour; `quiet` fades the letters.
pub fn project_tile<'a, M: 'a>(
    look: &Look,
    letters: String,
    icon: Option<&str>,
    color: u32,
    quiet: bool,
) -> Element<'a, M> {
    if let Some(path) = icon {
        let (raised, ring) = (look.p.raised, look.line);
        return container(super::project_icon(path, 14.0))
            .center_x(Length::Fixed(20.0))
            .center_y(Length::Fixed(20.0))
            .style(move |_| {
                let mut style = filled(raised, R_BADGE);
                style.border.color = ring;
                style.border.width = 1.0;
                style
            })
            .into();
    }
    let tone = rgb(color);
    let (tint, ink) = if look.light {
        (14.0, mix(tone, look.p.text, 40.0))
    } else {
        (10.0, tone)
    };
    let fade = if quiet { 55.0 } else { 100.0 };
    let fill = alpha(mix(tone, look.p.surface, tint), fade);
    let words = line(look, Role::Caption, Ink::Text, letters)
        .font(super::fonts::ui_semi())
        .color(alpha(ink, fade));
    container(words)
        .center_x(Length::Fixed(20.0))
        .center_y(Length::Fixed(20.0))
        .style(move |_| filled(fill, R_BADGE))
        .into()
}

/// The rule above the "No sessions" projects.
pub fn divider<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    super::card::seam(look)
}

/// What a rail tile shows.
pub struct RailTile {
    /// The project's letters.
    pub letters: String,
    /// Its picture, shown instead of the letters.
    pub icon: Option<String>,
    /// Its name and state, as the tooltip.
    pub tip: String,
    /// Its colour, as `0xrrggbb`.
    pub color: u32,
    /// It has sessions, so its ring is drawn.
    pub open: bool,
    /// A session is busy.
    pub working: bool,
    /// It holds the focused session.
    pub selected: bool,
    /// How many sessions wait for the user.
    pub needs: usize,
    /// A session finished and was not looked at.
    pub unread: bool,
    /// The pointer is on it.
    pub hovered: bool,
}

/// A 40 px project tile of the folded sidebar.
pub fn rail_tile<'a, M: Clone + 'a>(look: &Look, tile: RailTile, on_press: M) -> Element<'a, M> {
    let look = *look;
    let ring = if tile.working {
        Some(look.p.working)
    } else if tile.open {
        Some(rgb(tile.color))
    } else {
        None
    };
    let ink = alpha(look.p.text, if tile.open { 100.0 } else { 55.0 });
    let letters = line(&look, Role::Label, Ink::Text, tile.letters)
        .font(super::fonts::ui_semi())
        .color(ink);
    let selected = tile.selected;
    let faded = if tile.open || selected || tile.hovered {
        if tile.open {
            1.0
        } else {
            0.85
        }
    } else {
        0.55
    };
    let inside: Element<'a, M> = match tile.icon.as_deref() {
        Some(path) => super::project_icon_faded(path, 24.0, faded),
        None => letters.into(),
    };
    let face = super::press::press(container(inside).center(Length::Fill))
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(40.0))
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| {
            let lifted = selected
                || matches!(
                    status,
                    iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
                );
            iced::widget::button::Style {
                background: Some(Background::Color(look.p.raised)),
                text_color: look.p.text,
                border: Border {
                    color: ring.unwrap_or(look.line),
                    width: if ring.is_some() { 2.0 } else { 1.0 },
                    radius: if lifted { R_TILE } else { R_PILL }.into(),
                },
                ..iced::widget::button::Style::default()
            }
        });
    let mark_height = if selected {
        32.0
    } else if tile.hovered {
        20.0
    } else if tile.unread {
        8.0
    } else {
        0.0
    };
    let pill = container(
        Space::new()
            .width(Length::Fixed(4.0))
            .height(Length::Fixed(mark_height)),
    )
    .style(move |_| filled(look.p.text, 2.0));
    let mut layers = stack![container(face)
        .width(Length::Fill)
        .height(Length::Fixed(40.0))
        .center_x(Length::Fill)]
    .push(
        container(pill)
            .height(Length::Fixed(40.0))
            .align_y(Vertical::Center),
    );
    if tile.needs > 0 {
        let badge = container(
            line(&look, Role::Caption, Ink::Text, tile.needs.to_string()).color(look.p.bg),
        )
        .padding(Padding::from([0.0, SP1]))
        .style(move |_| filled(look.p.needs, R_PILL));
        layers = layers.push(
            container(badge)
                .width(Length::Fill)
                .height(Length::Fixed(40.0))
                .padding(Padding {
                    right: 8.0,
                    ..Padding::ZERO
                })
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(Vertical::Bottom),
        );
    }
    tip_on(&look, layers, tile.tip)
}

/// The height of one of the Sidebar frame's rows.
pub const NAV_ROW: f32 = 30.0;

/// A row of the Sidebar frame: a mark, its word and a quiet hint; `current` fills it.
pub fn nav_row<'a, M: Clone + 'a>(
    look: &Look,
    lead: Element<'a, M>,
    label: impl Into<String>,
    hint: Option<String>,
    current: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let ink = if current { Ink::Text } else { Ink::Text2 };
    let mut content = row![
        container(lead).center_x(Length::Fixed(20.0)),
        container(line(&look, Role::Body, ink, label.into()))
            .width(Length::Fill)
            .clip(true),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if let Some(hint) = hint {
        content = content.push(line(&look, Role::Caption, Ink::Text3, hint));
    }
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(NAV_ROW))
    .padding(Padding::from([0.0, SP2]))
    .on_press(on_press)
    .style(move |_, status| {
        let bg = match status {
            _ if current => look.press,
            iced::widget::button::Status::Hovered => look.hover,
            iced::widget::button::Status::Pressed => look.press,
            _ => Color::TRANSPARENT,
        };
        iced::widget::button::Style {
            background: Some(Background::Color(bg)),
            text_color: look.p.text,
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}

/// The tab of the current screen in the Sidebar frame: on the soft accent fill.
pub fn nav_current<'a, M: Clone + 'a>(
    look: &Look,
    icon: icons::Icon,
    label: &'static str,
    on_press: M,
) -> Element<'a, M> {
    let paint = (look.accent_soft, look.accent_soft_hover, look.accent_ink);
    pill((icon, label), NAV_ROW, paint, on_press)
}

/// The height of the frame's New session button.
pub const NEW_PILL: f32 = 36.0;

/// The frame's New session: an accent pill.
pub fn new_pill<'a, M: Clone + 'a>(look: &Look, on_press: M) -> Element<'a, M> {
    let hover = super::look::mix(Color::WHITE, look.p.accent, 10.0);
    let paint = (look.p.accent, hover, look.p.on_accent);
    pill((icons::PLUS, "New session"), NEW_PILL, paint, on_press)
}

fn pill<'a, M: Clone + 'a>(
    (icon, label): (icons::Icon, &'static str),
    height: f32,
    (rest, hover, ink): (Color, Color, Color),
    on_press: M,
) -> Element<'a, M> {
    let (size, _, font) = super::Role::Body.metrics();
    let content = row![
        container(super::icon_sized(icon, ICON_MD, ink)).center_x(Length::Fixed(20.0)),
        iced::widget::text(label).size(size).font(font).color(ink),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .padding(Padding::from([0.0, SP2]))
    .on_press(on_press)
    .style(move |_, status| {
        let bg = match status {
            iced::widget::button::Status::Hovered => hover,
            _ => rest,
        };
        iced::widget::button::Style {
            background: Some(Background::Color(bg)),
            text_color: ink,
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        }
    })
    .into()
}

/// The sidebar's surface: `width` wide with a seam at its end.
pub fn column_surface<'a, M: 'a>(
    look: &Look,
    width: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let chrome = look.p.chrome;
    row![
        container(content)
            .width(Length::Fixed(width - 1.0))
            .height(Length::Fill)
            .style(move |_| filled(chrome, 0.0)),
        super::card::seam_v(look),
    ]
    .into()
}

/// One slice of the tinted block behind the sessions that wait for the person; its ends are round.
pub fn needs_wash<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    first: bool,
    last: bool,
) -> Element<'a, M> {
    let fill = super::look::mix(look.p.needs, look.p.chrome, 12.0);
    let (top, bottom) = (
        if first { super::tokens::R_CARD } else { 0.0 },
        if last { super::tokens::R_CARD } else { 0.0 },
    );
    iced::widget::container(content)
        .width(iced::Length::Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(fill)),
            border: iced::Border {
                radius: iced::border::Radius::default().top(top).bottom(bottom),
                ..iced::Border::default()
            },
            ..iced::widget::container::Style::default()
        })
        .into()
}
