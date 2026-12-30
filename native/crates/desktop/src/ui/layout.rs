//! The shared app frame: the single top bar, the view switch, page headers, sections,
//! the project sidebar, the side panel and scrolling pages.

use super::look::{mix, Ink, Look};
use super::tokens::*;
use super::typo::{tc, Role};
use iced::alignment::Vertical;
use iced::gradient::Linear;
use iced::widget::{column, container, row, scrollable, svg, Space};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length, Padding};

/// Dawsha's mark as Dawsha 1 ships it: the same colours in every theme.
pub fn logo_svg() -> &'static str {
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256"><rect x="8" y="8" width="240" height="240" rx="58" fill="#0c0e12"/><path d="M51 62h154a25 25 0 0 1 25 25v84a25 25 0 0 1-25 25h-74l-38 30v-30H51a25 25 0 0 1-25-25V87a25 25 0 0 1 25-25Z" fill="#34d399"/><path d="m61 114 27 19-27 19m56 1h34" fill="none" stroke="#06281c" stroke-width="14" stroke-linecap="round" stroke-linejoin="round"/><rect x="166" y="108" width="33" height="10" rx="5" fill="#06281c"/><rect x="166" y="128" width="33" height="10" rx="5" fill="#06281c"/><rect x="166" y="148" width="33" height="10" rx="5" fill="#06281c"/></svg>"##
}

/// Dawsha's logo mark at `side` pixels.
pub fn logo<'a, M: 'a>(_look: &Look, side: f32) -> Element<'a, M> {
    svg(svg::Handle::from_memory(logo_svg().as_bytes()))
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .into()
}

/// The logo as the top bar's first button.
pub fn logo_button<'a, M: Clone + 'a>(look: &Look, on_press: M) -> Element<'a, M> {
    let look = *look;
    let button = super::press::press(
        container(logo(&look, H_SM))
            .center_x(Length::Fixed(H_MD))
            .center_y(Length::Fixed(H_LG)),
    )
    .padding(0)
    .on_press(on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(
            if status == iced::widget::button::Status::Hovered {
                look.hover
            } else {
                Color::TRANSPARENT
            },
        )),
        border: Border {
            radius: R_PILL.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    });
    super::button::tip_on(&look, button, "Dawsha")
}

/// One top-level view in the view switch.
pub struct View<M> {
    /// One word.
    pub label: &'static str,
    /// Whether this is the current view.
    pub current: bool,
    /// Opens the view.
    pub on_press: M,
}

/// The view switch: words in pills, the current one filled with the accent.
pub fn view_switch<'a, M: Clone + 'a>(look: &Look, views: Vec<View<M>>) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Center);
    let chosen = views.iter().position(|view| view.current);
    for view in views {
        let current = view.current;
        strip = strip.push(
            super::press::press(
                container(super::typo::plain(Role::Label, view.label))
                    .height(Length::Fill)
                    .align_y(Vertical::Center),
            )
            .height(Length::Fixed(30.0))
            .padding(Padding::from([0.0, SP3]))
            .on_press(view.on_press)
            .style(move |_, status| {
                let (bg, ink) = match (current, status) {
                    // The sliding pill under the strip paints the current view's fill.
                    (true, _) => (Color::TRANSPARENT, look.p.on_accent),
                    (false, iced::widget::button::Status::Hovered) => (look.hover, look.p.text),
                    (false, iced::widget::button::Status::Pressed) => (look.press, look.p.text),
                    _ => (Color::TRANSPARENT, look.p.text2),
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
            }),
        );
    }
    let pill = super::slide::Mark::Pill {
        fill: look.p.accent,
        edge: Color::TRANSPARENT,
        radius: look.corners(R_PILL),
    };
    super::slide::slide(strip, chosen, pill).into()
}

/// The views that stay in the top bar, as indices into `widths` in their order. When they all fit in
/// `available` pixels they all stay; otherwise the leading views that fit beside a "More" button of
/// `more` pixels stay, and the `selected` view is kept even when it would fold.
pub fn inline_views(
    widths: &[f32],
    selected: Option<usize>,
    available: f32,
    more: f32,
) -> Vec<usize> {
    if widths.iter().sum::<f32>() <= available {
        return (0..widths.len()).collect();
    }
    let mut used = more;
    let mut count = 0;
    for width in widths {
        if used + width > available {
            break;
        }
        used += width;
        count += 1;
    }
    let mut shown: Vec<usize> = (0..count).collect();
    if let Some(selected) = selected.filter(|&at| at >= count && at < widths.len()) {
        shown.pop();
        shown.push(selected);
    }
    shown
}

/// The single app top bar: logo, views, a context slot, utilities and the New session button. `end` is the room the
/// window's own buttons take after them.
pub fn top_bar<'a, M: 'a>(
    look: &Look,
    logo_button: Element<'a, M>,
    views: Element<'a, M>,
    context: Option<Element<'a, M>>,
    utilities: Vec<Element<'a, M>>,
    new_session: Element<'a, M>,
    end: f32,
) -> Element<'a, M> {
    let mut bar = row![logo_button, views]
        .spacing(SP2)
        .align_y(Vertical::Center);
    if let Some(context) = context {
        bar = bar.push(context);
    }
    bar = bar.push(Space::new().width(Length::Fill));
    let mut tools = row![].spacing(SP1).align_y(Vertical::Center);
    for item in utilities {
        tools = tools.push(item);
    }
    bar = bar.push(tools).push(new_session);
    let chrome = look.p.chrome;
    column![
        container(bar)
            .height(Length::Fixed(TOP_BAR - 1.0))
            .width(Length::Fill)
            .padding(Padding::from([0.0, SP4]).right(SP4 + end))
            .align_y(Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(chrome)),
                ..container::Style::default()
            }),
        super::card::seam(&look.bare()),
    ]
    .into()
}

/// A page header: the title, an optional subtitle, and end-aligned actions (one primary at most).
pub fn page_header<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    subtitle: Option<String>,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut words = column![tc(look, Role::PageTitle, Ink::Text, title.into())];
    if let Some(subtitle) = subtitle {
        words = words.push(tc(look, Role::Secondary, Ink::Text3, subtitle));
    }
    let mut head = row![container(words).width(Length::Fill)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    for item in trailing {
        head = head.push(item);
    }
    column![
        container(head)
            .padding(Padding::from([SP4, SP6]))
            .width(Length::Fill),
        super::card::seam(look)
    ]
    .into()
}

/// The header of a full page: the title, one line about it and end-aligned actions, over a seam.
pub fn page_head<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let words = column![
        tc(look, Role::PageTitle, Ink::Text, title.into()),
        tc(look, Role::Body, Ink::Text2, subtitle.into()),
    ]
    .spacing(SP1);
    let mut head = row![container(words).width(Length::Fill)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    for item in trailing {
        head = head.push(item);
    }
    column![
        container(head)
            .padding(Padding::from([SP5, SP7]))
            .width(Length::Fill),
        super::card::seam(look)
    ]
    .into()
}

/// The tall Home header: the greeting in display type over a soft accent wash.
pub fn hero_header<'a, M: 'a>(
    look: &Look,
    title: Option<String>,
    subtitle: impl Into<String>,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut words = column![];
    if let Some(title) = title {
        words = words.push(tc(look, Role::Display, Ink::Text, title));
    }
    words = words.push(tc(look, Role::Secondary, Ink::Text2, subtitle.into()));
    let mut head = row![container(words).width(Length::Fill)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    for item in trailing {
        head = head.push(item);
    }
    let wash = Linear::new(Degrees(90.0))
        .add_stop(0.0, mix(look.p.accent, look.p.bg, 8.0))
        .add_stop(0.55, look.p.bg)
        .add_stop(1.0, look.p.bg);
    // The ambient light is the wash on Lantern.
    let wash = (!look.lit()).then_some(Background::Gradient(Gradient::Linear(wash)));
    column![
        container(head)
            .padding(Padding::from([SP5, SP6]))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: wash,
                ..container::Style::default()
            }),
        super::card::seam(look),
    ]
    .into()
}

/// A section: a title, an optional description and its content, with no box of its own.
pub fn section<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    description: Option<String>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let mut head = column![tc(look, Role::SectionTitle, Ink::Text, title.into())].spacing(SP1);
    if let Some(description) = description {
        head = head
            .push(container(tc(look, Role::Secondary, Ink::Text2, description)).max_width(MEASURE));
    }
    column![head, content.into()].spacing(SP3).into()
}

/// A vertically scrolling page with the page padding; the scrollbar never covers content.
pub fn page<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    page_scroll(look, None, content)
}

/// [`page`] with a scroll id, so the page can be scrolled from code.
pub fn page_scroll<'a, M: 'a>(
    look: &Look,
    id: Option<iced::widget::Id>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    scrollable(
        container(content)
            .padding(Padding {
                top: SP5,
                right: SP6,
                bottom: SP8,
                left: SP6,
            })
            .width(Length::Fill),
    )
    .id(id.unwrap_or_else(iced::widget::Id::unique))
    .direction(thin())
    .height(Length::Fill)
    .style(move |theme, status| scroll_style(&look, theme, status))
    .into()
}

/// A plain vertical scroll area with the design's thin scrollbar.
pub fn scroll<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .direction(thin())
        .height(Length::Fill)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// A scroll area for a talk: it opens at its newest line and stays there as lines arrive.
pub fn scroll_talk<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .direction(thin())
        .anchor_bottom()
        .height(Length::Fill)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// A vertical scroll area whose scrollbar is never drawn: the wheel moves it.
pub fn scroll_bare<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::hidden(),
        ))
        .height(Length::Fill)
        .into()
}

/// Gives any scroll area the design's scrollbar colours.
pub fn themed<'a, M: 'a>(
    look: &Look,
    area: scrollable::Scrollable<'a, M>,
) -> scrollable::Scrollable<'a, M> {
    let look = *look;
    area.style(move |theme, status| scroll_style(&look, theme, status))
}

/// The widget id of the right side panel's scroll area.
pub const SIDE_SCROLL: &str = "side-panel-body";

pub fn named_scroll<'a, M: 'a>(
    look: &Look,
    id: &'static str,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .id(iced::widget::Id::new(id))
        .direction(thin())
        .height(Length::Fill)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// [`named_scroll`] only as tall as what it holds, for a list inside a panel that shrinks to it.
pub fn named_scroll_fit<'a, M: 'a>(
    look: &Look,
    id: &'static str,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .id(iced::widget::Id::new(id))
        .direction(thin())
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// The Settings page's scroll area: one gutter around the page's column.
pub fn settings_scroll<'a, M: 'a>(
    look: &Look,
    id: iced::widget::Id,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    // The bar runs in the side padding, so the page stands in the same place with and without it.
    let bar = scrollable::Scrollbar::new()
        .width(LIST_BAR)
        .scroller_width(6);
    scrollable(container(content).padding(SP7).width(Length::Fill))
        .id(id)
        .direction(scrollable::Direction::Vertical(bar))
        .height(Length::Fill)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// A plain vertical scroll area sized as one pane in a split view.
pub fn scroll_sized<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    width: Length,
    height: Length,
) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .direction(thin())
        .width(width)
        .height(height)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// A scroll region that fills its place and can be scrolled by `id`.
pub fn scroll_named<'a, M: 'a>(
    look: &Look,
    id: &'static str,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .id(iced::widget::Id::new(id))
        .direction(thin())
        .height(Length::Fill)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// [`scroll`] that reports where it is scrolled to, for lists that build only the rows in view.
pub fn scroll_watched<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    on_scroll: impl Fn(scrollable::Viewport) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .direction(thin())
        .height(Length::Fill)
        .on_scroll(on_scroll)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// [`scroll`] that is only as tall as its content, up to `height`; for lists in popups.
pub fn scroll_fit<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    container(
        scrollable(content)
            .direction(thin())
            .style(move |theme, status| scroll_style(&look, theme, status)),
    )
    .max_height(height)
    .into()
}

/// [`scroll_fit`] with an id, so it can be scrolled from code.
pub fn scroll_fit_named<'a, M: 'a>(
    look: &Look,
    id: &'static str,
    content: impl Into<Element<'a, M>>,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    container(
        scrollable(content)
            .id(iced::widget::Id::new(id))
            .direction(thin())
            .style(move |theme, status| scroll_style(&look, theme, status)),
    )
    .max_height(height)
    .into()
}

const LIST_BAR: f32 = 6.0;
const LIST_BAR_GAP: f32 = 4.0;
/// The room [`scroll_listed`] keeps for its bar; what stands under such a list leaves the same free.
pub const LIST_BAR_ROOM: f32 = LIST_BAR + LIST_BAR_GAP;

/// [`scroll_watched`] with an id, so the list can also be scrolled from code.
pub fn scroll_listed<'a, M: 'a>(
    look: &Look,
    id: iced::widget::Id,
    content: impl Into<Element<'a, M>>,
    on_scroll: impl Fn(scrollable::Viewport) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    scrollable(content)
        .id(id)
        .direction(thin())
        .height(Length::Fill)
        .on_scroll(on_scroll)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// [`scroll_listed`] that keeps the bar's room when nothing scrolls, so its content never moves sideways.
pub fn scroll_gutter<'a, M: 'a>(
    look: &Look,
    id: iced::widget::Id,
    content: impl Into<Element<'a, M>>,
    on_scroll: impl Fn(scrollable::Viewport) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let content = container(content).padding(iced::Padding::ZERO.right(LIST_BAR_ROOM));
    let bar = scrollable::Scrollbar::new()
        .width(LIST_BAR)
        .scroller_width(6);
    scrollable(content)
        .id(id)
        .direction(scrollable::Direction::Vertical(bar))
        .height(Length::Fill)
        .on_scroll(on_scroll)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

fn thin() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(LIST_BAR)
            .scroller_width(6)
            .spacing(LIST_BAR_GAP),
    )
}

pub(super) fn scroll_style(
    look: &Look,
    theme: &iced::Theme,
    status: scrollable::Status,
) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let hovered = matches!(
        status,
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. }
    );
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(if hovered { look.line_strong } else { look.line }),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
        },
    };
    style.vertical_rail = rail;
    style.horizontal_rail = rail;
    style.container = container::Style::default();
    style
}

/// The left sidebar: a top row (search and tools), the scrolling body and a foot bar.
pub fn sidebar<'a, M: 'a>(
    look: &Look,
    top: Element<'a, M>,
    body: Element<'a, M>,
    foot: Element<'a, M>,
) -> Element<'a, M> {
    let chrome = look.p.chrome;
    row![
        container(column![
            container(top).padding(SP3),
            container(scroll(
                look,
                container(body).padding(Padding::from([0.0, SP2]))
            ))
            .height(Length::Fill),
            super::card::seam(look),
            container(foot)
                .height(Length::Fixed(44.0))
                .padding(Padding::from([0.0, SP2]))
                .align_y(Vertical::Center),
        ])
        .width(Length::Fixed(SIDEBAR - 1.0))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(chrome)),
            ..container::Style::default()
        }),
        super::card::seam_v(look),
    ]
    .into()
}

/// The side panel, a floating card beside the work: a head with its title and tools, its tabs, a
/// scrolling body and an optional foot.
pub fn side_panel<'a, M: 'a>(
    look: &Look,
    head: Element<'a, M>,
    tabs: Element<'a, M>,
    body: Element<'a, M>,
    foot: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let (surface, edge) = (look.panel_fill(), look.ringed(R_CARD));
    let shadow = look.pinned();
    let mut col = column![
        container(head)
            .height(Length::Fixed(TOP_BAR))
            .padding(Padding {
                top: 0.0,
                right: SP2,
                bottom: 0.0,
                left: SP4
            })
            .align_y(Vertical::Center),
        tabs,
        super::card::seam(look),
        container(named_scroll(
            look,
            SIDE_SCROLL,
            container(body).padding(SP4)
        ))
        .height(Length::Fill),
    ];
    if let Some(foot) = foot {
        col = col.push(super::card::seam(look)).push(
            container(foot)
                .height(Length::Fixed(52.0))
                .padding(Padding::from([0.0, SP4]))
                .align_y(Vertical::Center),
        );
    }
    let card = container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(look.edge().1.ceil())
        .style(move |_| container::Style {
            background: Some(Background::Color(surface)),
            border: edge,
            shadow,
            ..container::Style::default()
        });
    let card = super::paper::chalked(look, card.into(), look.edge().0, R_CARD);
    container(card)
        .width(Length::Fixed(SIDE_PANEL))
        .height(Length::Fill)
        .padding(Padding {
            top: SP2,
            right: SP2,
            bottom: SP2,
            left: 0.0,
        })
        .into()
}

/// A page with the same padding as [`page`] that does not scroll, for screens whose own panes
/// scroll and fill the height (a scroll area cannot hold content that fills its height).
pub fn page_fixed<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .padding(Padding {
            top: SP5,
            right: SP6,
            bottom: SP5,
            left: SP6,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A stage that scrolls both ways under a widget id, for a zoomed picture.
pub fn stage_scroll<'a, M: 'a>(
    look: &Look,
    id: iced::widget::Id,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let bar = scrollable::Scrollbar::new().width(6).scroller_width(6);
    scrollable(content)
        .id(id)
        .direction(scrollable::Direction::Both {
            vertical: bar,
            horizontal: bar,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |theme, status| scroll_style(&look, theme, status))
        .into()
}

/// A picture on its own rounded ground; white paper for a drawing that expects it.
pub fn paper<'a, M: 'a>(content: impl Into<Element<'a, M>>, white: bool) -> Element<'a, M> {
    iced::widget::container(content)
        .style(move |_| iced::widget::container::Style {
            background: white.then(|| iced::Color::WHITE.into()),
            border: iced::border::rounded(super::tokens::R_CONTROL),
            ..iced::widget::container::Style::default()
        })
        .into()
}
