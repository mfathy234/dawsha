//! List rows, group headers and settings panels.

use super::button::tip_on;
use super::icons::Icon;
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{fit_width, line, tc, Role};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, responsive, row, scrollable, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// What leads a row.
pub enum Lead<'a, M> {
    /// Nothing.
    None,
    /// A 16 px icon in tertiary ink.
    Icon(Icon),
    /// A 28 px round well holding an icon.
    Well(Icon),
    /// Any element (an agent mark).
    Element(Element<'a, M>),
}

/// A list row. Build with [`list_row`], then convert into an element.
pub struct ListRow<'a, M> {
    look: Look,
    lead: Lead<'a, M>,
    title: String,
    strong: bool,
    plain: Option<Ink>,
    secondary: Option<String>,
    secondary_ink: Ink,
    meta: Option<String>,
    trailing: Vec<Element<'a, M>>,
    selected: bool,
    raised_selection: bool,
    compact: bool,
    slim: bool,
    on_press: Option<M>,
    font: Option<iced::Font>,
}

/// A row titled `title`.
pub fn list_row<'a, M>(look: &Look, title: impl Into<String>) -> ListRow<'a, M> {
    ListRow {
        look: *look,
        lead: Lead::None,
        title: title.into(),
        strong: true,
        plain: None,
        secondary: None,
        secondary_ink: Ink::Text3,
        meta: None,
        trailing: Vec::new(),
        selected: false,
        raised_selection: false,
        compact: false,
        slim: false,
        on_press: None,
        font: None,
    }
}

impl<'a, M: Clone + 'a> ListRow<'a, M> {
    /// What leads the row.
    pub fn lead(mut self, lead: Lead<'a, M>) -> Self {
        self.lead = lead;
        self
    }
    /// A medium-weight title, for lighter lists.
    pub fn light(mut self) -> Self {
        self.strong = false;
        self
    }
    /// A regular-weight title in `ink`, for rows of running text.
    pub fn plain(mut self, ink: Ink) -> Self {
        self.plain = Some(ink);
        self
    }
    /// A second line; the row becomes 52 px.
    pub fn secondary(mut self, text: impl Into<String>) -> Self {
        self.secondary = Some(text.into());
        self
    }
    /// The second line's colour, for one that says something is wrong.
    pub fn secondary_ink(mut self, ink: Ink) -> Self {
        self.secondary_ink = ink;
        self
    }
    /// Trailing meta text (a time, a size).
    pub fn meta(mut self, text: impl Into<String>) -> Self {
        self.meta = Some(text.into());
        self
    }
    /// A trailing chip or action; actions go last.
    pub fn trailing(mut self, item: impl Into<Element<'a, M>>) -> Self {
        self.trailing.push(item.into());
        self
    }
    /// Marks the row selected.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// Shows selection as a raised surface (the sidebar, which has accent elsewhere).
    pub fn raised_selection(mut self) -> Self {
        self.raised_selection = true;
        self
    }
    /// Uses the 28 px row height for dense trees and menus.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    /// [`ListRow::compact`] when `yes`.
    pub fn dense(mut self, yes: bool) -> Self {
        self.compact = yes;
        self
    }
    /// The side panel's rows: 28 px, or 40 with a second line, and `tighter` 4 less.
    pub fn slim(mut self, tighter: bool) -> Self {
        self.slim = true;
        self.compact = tighter;
        self
    }
    /// What pressing the row does.
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Enables or disables a row without changing its layout.
    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.on_press = message;
        self
    }
    /// Uses a chosen typeface for the row title.
    pub fn font(mut self, font: iced::Font) -> Self {
        self.font = Some(font);
        self
    }
}

/// One line of `title` that ends in "…" when it does not fit; the full text is in a tooltip then.
pub fn fit_line<'a, M: 'a>(look: &Look, role: Role, ink: Ink, title: String) -> Element<'a, M> {
    title_line(look, role, ink, title, None)
}

/// A row title that ends in "…" when the row is too narrow for it; the full title is in a tooltip then.
fn title_line<'a, M: 'a>(
    look: &Look,
    role: Role,
    ink: Ink,
    title: String,
    font: Option<iced::Font>,
) -> Element<'a, M> {
    let look = *look;
    responsive(move |size| {
        let shown = fit_width(&title, size.width, role, font);
        let mut text = line(&look, role, ink, shown.clone());
        if let Some(font) = font {
            text = text.font(font);
        }
        if shown == title {
            text.into()
        } else {
            tip_on(&look, text, title.clone())
        }
    })
    // The widget fills the height it is given by default, which would push the title off the row's middle.
    .height(Length::Shrink)
    .into()
}

impl<'a, M: Clone + 'a> From<ListRow<'a, M>> for Element<'a, M> {
    fn from(r: ListRow<'a, M>) -> Self {
        let look = r.look;
        let tall = r.secondary.is_some();
        let mut content = row![].spacing(10).align_y(Vertical::Center);
        match r.lead {
            Lead::None => {}
            Lead::Icon(icon) => {
                content = content.push(super::icon_sized(icon, ICON_MD, look.p.text3))
            }
            Lead::Well(icon) => {
                let fill = look.fill_neutral;
                content = content.push(
                    container(super::icon_sized(icon, ICON_MD, look.p.text2))
                        .center_x(Length::Fixed(H_MD))
                        .center_y(Length::Fixed(H_MD))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(fill)),
                            border: Border {
                                radius: R_PILL.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }),
                );
            }
            Lead::Element(element) => content = content.push(element),
        }
        // Words in a face of their own keep the printed size.
        let role = if r.strong && r.font.is_none() {
            Role::CardTitle
        } else {
            Role::Label
        };
        let (role, ink) = r.plain.map_or((role, Ink::Text), |ink| (Role::Body, ink));
        let title = title_line(&look, role, ink, r.title, r.font);
        let mut words = column![title];
        if let Some(secondary) = r.secondary {
            words = words.push(title_line(
                &look,
                Role::Secondary,
                r.secondary_ink,
                secondary,
                None,
            ));
        }
        content = content.push(container(words).width(Length::Fill).clip(true));
        if let Some(meta) = r.meta {
            content = content.push(line(&look, Role::Secondary, Ink::Text3, meta));
        }
        for item in r.trailing {
            content = content.push(item);
        }
        let height = if r.slim {
            let base = if tall { 40.0 } else { 28.0 };
            if r.compact {
                base - SP1
            } else {
                base
            }
        } else if tall && r.compact {
            40.0
        } else if tall {
            ROW_TALL
        } else if r.compact {
            28.0
        } else {
            ROW
        };
        let selected = r.selected;
        let raised = r.raised_selection;
        super::press::press(
            container(content)
                .height(Length::Fill)
                .align_y(Vertical::Center),
        )
        .row()
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding(Padding::from([
            0.0,
            if r.compact || r.slim { SP2 } else { SP3 },
        ]))
        .on_press_maybe(r.on_press)
        .style(move |_, status| row_style(&look, selected, raised, status))
        .into()
    }
}

/// The style of a list row: fills only, and a quiet ring round a raised selection.
pub fn row_style(
    look: &Look,
    selected: bool,
    raised: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let (bg, edge, width) = match (selected, status) {
        (true, _) if raised => (look.p.raised, look.ring, 1.0),
        (true, _) => (look.accent_soft, Color::TRANSPARENT, 0.0),
        (false, iced::widget::button::Status::Hovered) => (look.hover, Color::TRANSPARENT, 0.0),
        (false, iced::widget::button::Status::Pressed) => (look.press, Color::TRANSPARENT, 0.0),
        _ => (Color::TRANSPARENT, Color::TRANSPARENT, 0.0),
    };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        text_color: look.p.text,
        border: Border {
            color: edge,
            width,
            radius: R_TILE.into(),
        },
        ..iced::widget::button::Style::default()
    }
}

/// A row of any height that is one target; the selected one is raised.
pub fn tall_row<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    selected: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .row()
        .width(Length::Fill)
        .padding(SP3)
        .on_press(on_press)
        .style(move |_, status| {
            let mut style = row_style(&look, selected, true, status);
            style.border.width = 0.0;
            style
        })
        .into()
}

/// An answer offered as a full-width raised bar.
pub fn option_row<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .width(Length::Fill)
        .padding(Padding::from([(super::tokens::H_XL - 20.0) / 2.0, SP3]))
        .on_press(on_press)
        .style(move |_, status| {
            let mut style = row_style(&look, false, false, status);
            if status == iced::widget::button::Status::Active {
                style.background = Some(Background::Color(look.p.raised));
            }
            style
        })
        .into()
}

/// A 28 px group header: a medium tertiary label, an optional count and trailing tools.
pub fn group_header<'a, M: 'a>(
    look: &Look,
    label: impl Into<String>,
    trailing: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut head = row![
        line(look, Role::Secondary, Ink::Text3, label.into()).font(super::fonts::ui_medium()),
        Space::new().width(Length::Fill)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    for item in trailing {
        head = head.push(item);
    }
    container(head)
        .height(Length::Fixed(H_MD))
        .padding(Padding::from([0.0, SP3]))
        .align_y(Vertical::Center)
        .into()
}

/// One settings row: a title, an optional description and its control at the end.
pub fn setting_row<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    description: Option<String>,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let mut words = column![tc(look, Role::Label, Ink::Text, title.into())].spacing(2);
    if let Some(description) = description {
        words = words.push(tc(look, Role::Secondary, Ink::Text2, description));
    }
    container(
        row![container(words).width(Length::Fill), control.into()]
            .spacing(SP4)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([SP3, SP4]))
    .style(|_| container::Style::default())
    .into()
}

/// [`setting_row`] for a card that already pads its sides, so the words line up with the card's own.
pub fn setting_row_flush<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    description: Option<String>,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let mut words = column![tc(look, Role::Label, Ink::Text, title.into())].spacing(2);
    if let Some(description) = description {
        words = words.push(tc(look, Role::Secondary, Ink::Text2, description));
    }
    container(
        row![container(words).width(Length::Fill), control.into()]
            .spacing(SP4)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .padding(Padding::from([SP3, 0.0]))
    .into()
}

/// The widest a settings hint runs before it wraps.
const HINT_W: f32 = MEASURE;

fn pref_words<'a, M: 'a>(look: &Look, title: String, hint: Option<String>) -> Element<'a, M> {
    let name = tc(look, Role::DialogTitle, Ink::Text, title).wrapping(Wrapping::WordOrGlyph);
    let mut words = column![name];
    if let Some(hint) = hint {
        words = words.push(tc(look, Role::Body, Ink::Text2, hint));
    }
    container(container(words).max_width(HINT_W))
        .width(Length::Fill)
        .into()
}

/// A row of a settings page: as [`setting_row`], and never shorter than the other rows.
pub fn pref_row<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    hint: Option<String>,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let floor = Space::new().height(Length::Fixed(ROW_SETTING - 2.0 * SP3));
    let body = row![pref_words(look, title.into(), hint), control.into()]
        .spacing(SP4)
        .align_y(Vertical::Center);
    container(row![floor, body].align_y(Vertical::Center))
        .width(Length::Fill)
        .padding(Padding::from([SP3, SP4]))
        .into()
}

/// A settings row whose controls are too wide to sit beside the words, so they stand under them.
pub fn pref_stack<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    hint: Option<String>,
    controls: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(column![pref_words(look, title.into(), hint), controls.into()].spacing(SP2))
        .width(Length::Fill)
        .padding(Padding::from([SP3, SP4]))
        .into()
}

/// Rings the row the keyboard is on and tints a row the search found, without moving anything.
/// `ends` says whether the row is the first and the last of its card, whose corners the tint follows.
pub fn row_mark<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    focused: bool,
    found: bool,
    (first, last): (bool, bool),
) -> Element<'a, M> {
    let look = *look;
    let radius = if focused {
        R_TILE.into()
    } else {
        // The card's own, which some themes cut or draw by hand.
        let card = look.corners(R_CARD);
        let corner = |end: bool, radius: f32| if end { radius } else { 0.0 };
        iced::border::Radius {
            top_left: corner(first, card.top_left),
            top_right: corner(first, card.top_right),
            bottom_right: corner(last, card.bottom_right),
            bottom_left: corner(last, card.bottom_left),
        }
    };
    container(content)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: found.then_some(Background::Color(look.accent_soft)),
            border: Border {
                color: if focused {
                    look.focus
                } else {
                    Color::TRANSPARENT
                },
                width: if focused { 2.0 } else { 0.0 },
                radius,
            },
            ..container::Style::default()
        })
        .into()
}

/// `row` led by `icon`; `None` leaves the icon's place empty, so the words of a card's rows line up.
pub fn led_row<'a, M: 'a>(
    look: &Look,
    icon: Option<Icon>,
    row: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let mark: Element<'a, M> = match icon {
        Some(icon) => super::icon_sized(icon, ICON_XL, look.p.text2),
        None => Space::new().width(Length::Fixed(ICON_XL)).into(),
    };
    row![container(mark).padding(Padding::ZERO.left(SP4)), row.into()]
        .align_y(Vertical::Center)
        .into()
}

/// A section of a settings page: its title and sentence over its card.
pub fn pref_group<'a, M: 'a>(
    look: &Look,
    title: &'static str,
    hint: &'static str,
    card: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    if title.is_empty() {
        return card.into();
    }
    let mut words = column![tc(look, Role::PageTitle, Ink::Text, title)].spacing(SP1);
    if !hint.is_empty() {
        words = words.push(container(tc(look, Role::Body, Ink::Text2, hint)).max_width(MEASURE));
    }
    column![words, card.into()].spacing(SP3).into()
}

/// A [`group_header`] that folds its group; without a press it only names it.
pub fn fold_header<'a, M: Clone + 'a>(
    look: &Look,
    label: &'static str,
    open: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let arrow = if open {
        super::icons::CHEVRON_DOWN
    } else {
        super::icons::CHEVRON_RIGHT
    };
    let trailing = on_press
        .is_some()
        .then(|| super::icon_sized(arrow, ICON_SM, look.p.text3));
    super::press::press(group_header(&look, label, trailing.into_iter().collect()))
        .width(Length::Fill)
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |_, status| row_style(&look, false, false, status))
        .into()
}

/// A settings row that is one target from edge to edge: it opens something.
pub fn card_row<'a, M: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .width(Length::Fill)
        .padding(0)
        .on_press(on_press)
        .style(move |_, status| {
            let mut style = row_style(&look, false, false, status);
            style.border.radius = R_CARD.into();
            style
        })
        .into()
}

/// One entry of the settings menu, marked as the top bar marks the open page.
pub fn menu_tab<'a, M: Clone + 'a>(
    look: &Look,
    icon: Icon,
    label: &'static str,
    chosen: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let ink = if chosen {
        look.chosen_colors().1
    } else {
        look.p.text2
    };
    let role = if super::paper::on() {
        Role::Nav
    } else {
        Role::Label
    };
    let face = row![
        super::icon_sized(icon, ICON_MD, ink),
        line(&look, role, Ink::Text2, label).color(ink),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let tab: Element<'a, M> = super::press::press(
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, SP3]))
    .on_press(on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            _ if chosen => look.marked_fill(look.chosen_colors().0),
            iced::widget::button::Status::Hovered => look.hover,
            iced::widget::button::Status::Pressed => look.press,
            _ => Color::TRANSPARENT,
        })),
        text_color: look.p.text,
        border: if chosen {
            look.chosen()
        } else {
            Border {
                radius: R_PILL.into(),
                ..Border::default()
            }
        },
        ..iced::widget::button::Style::default()
    })
    .into();
    if chosen {
        look.marked_row(tab, H_LG)
    } else {
        tab
    }
}

/// A settings panel: rows in one card.
pub fn panel<'a, M: 'a>(look: &Look, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    let mut list = column![];
    for (at, item) in rows.into_iter().enumerate() {
        if at > 0 {
            let line = container(super::card::seam(look)).padding(Padding::from([0.0, SP4]));
            list = list.push(line);
        }
        list = list.push(container(item).height(Length::Shrink));
    }
    super::card::card(look, list).padding(0).into()
}

/// A table header cell: 34 px, secondary medium text.
pub fn head_cell<'a, M: 'a>(
    look: &Look,
    label: impl Into<String>,
    width: Length,
) -> Element<'a, M> {
    let bg = super::look::mix(look.p.text, look.p.chrome, 5.0);
    let cell = container(
        line(look, Role::Secondary, Ink::Text2, label.into()).font(super::fonts::ui_medium()),
    )
    .width(width)
    .height(Length::Fixed(34.0))
    .padding(Padding::from([0.0, 10.0]))
    .align_y(Vertical::Center)
    .clip(true);
    super::surface::head_band(bg, cell)
}

/// A [`head_cell`] that orders its column when pressed; `right` sets numbers' heads to the end.
pub fn sort_head<'a, M: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    width: Length,
    right: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let bg = super::look::mix(look.p.text, look.p.chrome, 5.0);
    let words = container(
        line(&look, Role::Secondary, Ink::Text2, label.into()).font(super::fonts::ui_medium()),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Vertical::Center)
    .align_x(if right {
        iced::alignment::Horizontal::Right
    } else {
        iced::alignment::Horizontal::Left
    });
    let press = super::press::press(words)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([0.0, 10.0]))
        .on_press(on_press)
        .style(move |_, status| iced::widget::button::Style {
            background: Some(Background::Color(match status {
                iced::widget::button::Status::Hovered => look.hover,
                iced::widget::button::Status::Pressed => look.press,
                _ => Color::TRANSPARENT,
            })),
            text_color: look.p.text,
            ..iced::widget::button::Style::default()
        });
    let cell = container(press)
        .width(width)
        .height(Length::Fixed(34.0))
        .clip(true);
    super::surface::head_band(bg, cell)
}

/// A horizontally scrollable table with a fixed header and vertically scrolling rows.
pub fn sticky_table<'a, M: 'a>(
    look: &Look,
    header: impl Into<Element<'a, M>>,
    rows: impl Into<Element<'a, M>>,
    height: Length,
) -> Element<'a, M> {
    let look = *look;
    let content = container(column![
        header.into(),
        container(super::layout::scroll(&look, rows)).width(Length::Shrink)
    ])
    .width(Length::Shrink)
    .height(height);
    scrollable(content)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(6)
                .spacing(4),
        ))
        .height(height)
        .style(move |theme, status| super::layout::scroll_style(&look, theme, status))
        .into()
}

/// A data-grid cell: 36 px, mono text; pressing it (when editable) picks the cell. `null` shows as a quiet word.
pub fn data_cell<'a, M: Clone + 'a>(
    look: &Look,
    value: impl Into<String>,
    null: bool,
    width: Length,
    on_press: Option<M>,
) -> Element<'a, M> {
    data_cell_aligned(look, value, null, width, false, on_press)
}

/// A data-grid cell with optional right alignment for numeric values.
pub fn data_cell_aligned<'a, M: Clone + 'a>(
    look: &Look,
    value: impl Into<String>,
    null: bool,
    width: Length,
    right_aligned: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let ink = if null { Ink::Text3 } else { Ink::Text };
    super::press::press(
        container(line(&look, Role::MonoSm, ink, value.into()))
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .align_x(if right_aligned {
                iced::alignment::Horizontal::Right
            } else {
                iced::alignment::Horizontal::Left
            })
            .clip(true),
    )
    .row()
    .width(width)
    .height(Length::Fixed(36.0))
    .padding(Padding::from([0.0, 10.0]))
    .on_press_maybe(on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            iced::widget::button::Status::Hovered => look.hover,
            iced::widget::button::Status::Pressed => look.press,
            _ => Color::TRANSPARENT,
        })),
        text_color: look.p.text,
        ..iced::widget::button::Style::default()
    })
    .into()
}

/// A bordered, rounded frame around a table.
pub fn table_frame<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(content)
        .padding(1)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.surface)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: R_CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
}
