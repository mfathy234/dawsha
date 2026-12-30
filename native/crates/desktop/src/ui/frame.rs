//! The pieces of the project sidebar: the find field, its rows, project marks and the rail tile.

use super::look::{alpha, Ink, Look};
use super::project_icon::{project_face, ProjectFace};
use super::tokens::*;
use super::typo::{fit_width, line, Role};
use super::{icons, tip_on};
use iced::alignment::Vertical;
use iced::widget::{container, mouse_area, responsive, row, stack, text_input, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The id of the find field, for focusing it.
pub const FIND_ID: &str = "sidebar-find";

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
    // On Chalkboard the row is hatched with chalk behind its words.
    let hatched = selected && look.stuff == Some(super::paper::Stuff::Slate);
    let height = spec.height;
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
            _ if hatched => (Color::TRANSPARENT, Color::TRANSPARENT),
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
    let face: Element<'a, M> = if hatched {
        super::paper::hatched(&look, face.into(), height)
    } else {
        face.into()
    };
    let body: Element<'a, M> = match actions {
        None => face,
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

/// The 20 px tile of a sidebar row; a project with nothing running is faded.
pub fn project_tile<'a, M: 'a>(look: &Look, face: &ProjectFace, quiet: bool) -> Element<'a, M> {
    project_face(look, face, 20.0, if quiet { QUIET } else { 1.0 })
}

/// How much of itself the tile of a project with nothing running keeps.
const QUIET: f32 = 0.72;

/// The rule above the "No sessions" projects.
pub fn divider<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    super::card::seam(look)
}

/// What a rail tile shows.
pub struct RailTile {
    /// Its letters, symbol or picture.
    pub face: ProjectFace,
    /// Its side in pixels.
    pub side: f32,
    /// Its name and state, as the tooltip.
    pub tip: String,
    /// It has sessions, so it is not faded.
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

/// What the ring round the open project takes from its tile on Front page and Pixel.
fn ring_room(look: &Look) -> f32 {
    if look.pixel() {
        10.0
    } else if look.news() {
        6.0
    } else {
        0.0
    }
}

fn ring_of(look: &Look, selected: bool) -> Border {
    if !selected || !look.sharp() {
        return Border::default();
    }
    let color = if look.pixel() && look.light {
        look.p.text
    } else if look.pixel() {
        look.p.accent
    } else {
        look.edge().0
    };
    Border {
        color,
        width: look.edge().1,
        radius: R_CONTROL.into(),
    }
}

/// A project tile of the folded sidebar.
pub fn rail_tile<'a, M: Clone + 'a>(look: &Look, tile: RailTile, on_press: M) -> Element<'a, M> {
    let look = *look;
    let side = tile.side;
    // What is left beside the tile, up to the edge of the rail.
    let beside = (crate::theme::RAIL - side) / 2.0;
    let selected = tile.selected;
    let opacity = if tile.open || selected || tile.hovered {
        1.0
    } else {
        QUIET
    };
    let icon = project_face(
        &look,
        &tile.face,
        side - if selected { ring_room(&look) } else { 0.0 },
        opacity,
    );
    let icon = container(icon)
        .center(Length::Fixed(side))
        .style(move |_| container::Style {
            border: ring_of(&look, selected),
            ..container::Style::default()
        });
    let face = super::press::press(icon)
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .padding(0)
        .on_press(on_press)
        .style(|_, _| iced::widget::button::Style::default());
    let mark_height = if selected && look.pixel() {
        0.0
    } else if selected {
        side * 0.8
    } else if tile.hovered {
        side * 0.5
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
        .height(Length::Fixed(side))
        .center_x(Length::Fill)]
    .push(
        container(pill)
            .height(Length::Fixed(side))
            .align_y(Vertical::Center),
    );
    if tile.working {
        let dot = container(
            Space::new()
                .width(Length::Fixed(10.0))
                .height(Length::Fixed(10.0)),
        )
        .style(move |_| {
            let mut style = filled(look.p.working, R_PILL);
            style.border.color = look.p.bg;
            style.border.width = 2.0;
            style
        });
        layers = layers.push(
            container(dot)
                .width(Length::Fill)
                .padding(Padding {
                    right: beside - 5.0,
                    ..Padding::ZERO
                })
                .align_x(iced::alignment::Horizontal::Right),
        );
    }
    if tile.needs > 0 {
        let badge = container(
            line(&look, Role::Caption, Ink::Text, tile.needs.to_string()).color(look.p.bg),
        )
        .padding(Padding::from([0.0, SP1]))
        .style(move |_| filled(look.p.needs, R_PILL));
        layers = layers.push(
            container(badge)
                .width(Length::Fill)
                .height(Length::Fixed(side))
                .padding(Padding {
                    right: beside - 4.0,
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
    let trailing = hint.map(|hint| line(look, Role::Caption, Ink::Text3, hint).into());
    nav_row_ending(look, lead, label, trailing, current, on_press)
}

/// A [`nav_row`] that ends in an element: a count, a chevron.
pub fn nav_row_ending<'a, M: Clone + 'a>(
    look: &Look,
    lead: Element<'a, M>,
    label: impl Into<String>,
    trailing: Option<Element<'a, M>>,
    current: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let ink = if current { Ink::Text } else { Ink::Text2 };
    let mut content = row![
        container(lead).center_x(Length::Fixed(20.0)),
        // As high as the row: a handwritten "g" reaches further down than its line.
        container(line(&look, Role::Nav, ink, label.into()))
            .width(Length::Fill)
            .height(Length::Fixed(NAV_ROW))
            .align_y(Vertical::Center)
            .clip(true),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if let Some(trailing) = trailing {
        content = content.push(trailing);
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
    let paint = (
        look.marked_fill(look.chosen_colors().0),
        look.marked_fill(if look.sharp() {
            look.accent_hover
        } else {
            look.accent_soft_hover
        }),
        look.chosen_colors().1,
    );
    let shape = (NAV_ROW, Role::Nav, look.chosen());
    look.marked_row(pill((icon, label), shape, paint, on_press), NAV_ROW)
}

/// The height of the frame's New session button.
pub const NEW_PILL: f32 = 36.0;

/// The frame's New session: an accent pill.
pub fn new_pill<'a, M: Clone + 'a>(look: &Look, on_press: M) -> Element<'a, M> {
    let hover = super::look::mix(Color::WHITE, look.p.accent, 10.0);
    let paint = (look.p.accent, hover, look.p.on_accent);
    let border = Border {
        radius: look.block(R_PILL),
        ..Border::default()
    };
    let role = if look.sharp() {
        Role::Action
    } else {
        Role::Body
    };
    let shape = (NEW_PILL, role, border);
    pill((icons::PLUS, "New session"), shape, paint, on_press)
}

fn pill<'a, M: Clone + 'a>(
    (icon, label): (icons::Icon, &'static str),
    (height, role, border): (f32, Role, Border),
    (rest, hover, ink): (Color, Color, Color),
    on_press: M,
) -> Element<'a, M> {
    let (size, _, font) = role.metrics();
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
            border,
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
        super::card::seam_v(&look.bare()),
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
    let fill = match look.glass {
        Some(_) => alpha(look.second_key, 13.0),
        None => super::look::mix(look.p.needs, look.p.chrome, 12.0),
    };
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
