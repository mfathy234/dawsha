//! Segmented control: one choice between two to five modes of the same content.

use super::icons::Icon;
use super::look::Look;
use super::tokens::*;
use super::typo::Role;
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// How loud the selected segment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegStyle {
    /// Selected segment filled with the accent.
    Accent,
    /// Selected segment is a surface chip: for bars that already hold an accent element.
    Quiet,
    /// Outlined track; the selected segment has an accent line under its words.
    Underline,
}

/// One segment: its word, whether it is chosen, and the message that chooses it.
pub struct Segment<M> {
    /// One word.
    pub label: String,
    /// Whether this is the current mode.
    pub selected: bool,
    /// Chooses this mode; `None` disables it.
    pub on_press: Option<M>,
    /// An icon before the word.
    pub lead: Option<Icon>,
    /// An icon after the word.
    pub trail: Option<Icon>,
}

impl<M> Segment<M> {
    /// Puts an icon before the word.
    pub fn lead(mut self, icon: Icon) -> Self {
        self.lead = Some(icon);
        self
    }

    /// Puts an icon after the word.
    pub fn trail(mut self, icon: Icon) -> Self {
        self.trail = Some(icon);
        self
    }
}

/// A segment saying `label`.
pub fn segment<M>(label: impl Into<String>, selected: bool, on_press: M) -> Segment<M> {
    segment_maybe(label, selected, Some(on_press))
}

/// A segment that can be disabled while a document has an unsaved edit.
pub fn segment_maybe<M>(
    label: impl Into<String>,
    selected: bool,
    on_press: Option<M>,
) -> Segment<M> {
    Segment {
        label: label.into(),
        selected,
        on_press,
        lead: None,
        trail: None,
    }
}

/// A segmented control. `compact` is the 24 px size for toolbars and pane headers.
pub fn segmented<'a, M: Clone + 'a>(
    look: &Look,
    style: SegStyle,
    compact: bool,
    items: Vec<Segment<M>>,
) -> Element<'a, M> {
    let look = *look;
    let (height, pad) = if compact { (H_SM, 10.0) } else { (H_MD, 14.0) };
    let mut track = row![].spacing(SP_H).align_y(Vertical::Center);
    let chosen = items.iter().position(|item| item.selected);
    for item in items {
        let selected = item.selected;
        let ink = match (selected, style) {
            (true, SegStyle::Accent) => look.p.on_accent,
            (true, SegStyle::Quiet | SegStyle::Underline) => look.p.text,
            _ => look.p.text2,
        };
        let mut words = row![].spacing(SP1).align_y(Vertical::Center);
        if let Some(icon) = item.lead {
            words = words.push(super::icon_sized(icon, ICON_SM, ink));
        }
        words = words.push(super::typo::plain(Role::Label, item.label));
        if let Some(icon) = item.trail {
            words = words.push(super::icon_sized(icon, ICON_SM, ink));
        }
        let face = container(words)
            .height(Length::Fill)
            .align_y(Vertical::Center);
        track = track.push(
            super::press::press(face)
                .height(Length::Fixed(height))
                .padding(Padding::from([0.0, pad]))
                .on_press_maybe(item.on_press)
                .style(move |_, status| segment_style(&look, style, selected, status)),
        );
    }
    let pill = match style {
        SegStyle::Accent => super::slide::Mark::Pill {
            fill: look.p.accent,
            edge: Color::TRANSPARENT,
            radius: R_PILL,
        },
        SegStyle::Quiet => super::slide::Mark::Pill {
            fill: look.p.pop,
            edge: look.sel_ring,
            radius: R_PILL,
        },
        SegStyle::Underline => super::slide::Mark::Underline {
            color: look.p.accent,
            height: 2.0,
            inset: SP3,
        },
    };
    container(super::slide::slide(track, chosen, pill))
        .padding(3)
        .style(move |_| track_style(&look, style))
        .into()
}

/// The track under the segments: outlined for the accent style, a bare fill for the quiet one.
pub fn track_style(look: &Look, style: SegStyle) -> container::Style {
    let (fill, edge, width) = match style {
        SegStyle::Accent | SegStyle::Underline => (look.p.surface, look.line, 1.0),
        SegStyle::Quiet => (look.hover, Color::TRANSPARENT, 0.0),
    };
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge,
            width,
            radius: R_PILL.into(),
        },
        ..container::Style::default()
    }
}

/// The style of one segment in `status`.
pub fn segment_style(
    look: &Look,
    style: SegStyle,
    selected: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    use iced::widget::button::Status::{Disabled, Hovered, Pressed};
    let (bg, ink) = match (selected, style, status) {
        // The sliding pill paints the chosen segment's fill and edge.
        (true, SegStyle::Accent, _) => (Color::TRANSPARENT, look.p.on_accent),
        (true, SegStyle::Quiet | SegStyle::Underline, _) => (Color::TRANSPARENT, look.p.text),
        (false, _, Hovered) => (look.hover, look.p.text),
        (false, _, Pressed) => (look.press, look.p.text),
        (false, _, Disabled) => (Color::TRANSPARENT, super::look::alpha(look.p.text2, 55.0)),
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
}
