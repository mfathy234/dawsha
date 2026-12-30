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
    /// Selected segment in the soft accent of a chosen menu entry: for a settings row.
    Tinted,
    /// A recessed track with square-cut corners, for a pane's header: the chosen segment is a flat neutral chip.
    Inset,
    /// Plain track; the selected segment sits on a soft neutral fill.
    Soft,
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
    /// A key shown quietly after the word.
    pub key: Option<&'static str>,
    /// How many there are, quiet after the word.
    pub count: Option<usize>,
}

impl<M> Segment<M> {
    /// Puts an icon before the word.
    pub fn lead(mut self, icon: Icon) -> Self {
        self.lead = Some(icon);
        self
    }

    /// Puts a quiet key after the word.
    pub fn key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }

    /// Says how many there are, quietly after the word. Nothing is shown for none.
    pub fn count(mut self, count: usize) -> Self {
        self.count = (count > 0).then_some(count);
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
        key: None,
        count: None,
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
            (true, _) if look.sharp() => look.open_colors((look.tab_fill, look.p.text)).1,
            (true, SegStyle::Accent) => look.p.on_accent,
            (true, SegStyle::Tinted) => look.accent_ink,
            (true, SegStyle::Quiet | SegStyle::Soft | SegStyle::Inset) => look.p.text,
            _ => look.p.text2,
        };
        let mut words = row![].spacing(SP1).align_y(Vertical::Center);
        if let Some(icon) = item.lead {
            words = words.push(super::icon_sized(icon, ICON_SM, ink));
        }
        words = words.push(super::typo::plain(Role::Action, item.label));
        if let Some(key) = item.key {
            words = words.push(super::typo::line(
                &look,
                Role::MonoSm,
                super::Ink::Text3,
                key,
            ));
        }
        if let Some(count) = item.count {
            words = words.push(super::typo::line(
                &look,
                Role::Label,
                super::Ink::Text3,
                count.to_string(),
            ));
        }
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
        _ if look.sharp() => super::slide::Mark::Pill {
            fill: look.open_colors((look.tab_fill, look.p.text)).0,
            edge: look.open_edge(),
            radius: look.corners(R_BADGE),
        },
        SegStyle::Accent => super::slide::Mark::Pill {
            fill: look.p.accent,
            edge: Color::TRANSPARENT,
            radius: look.corners(R_PILL),
        },
        SegStyle::Tinted => super::slide::Mark::Pill {
            fill: look.accent_soft,
            edge: Color::TRANSPARENT,
            radius: look.corners(R_PILL),
        },
        SegStyle::Quiet => super::slide::Mark::Pill {
            fill: look.p.pop,
            edge: look.sel_ring,
            radius: look.corners(R_PILL),
        },
        SegStyle::Inset => super::slide::Mark::Pill {
            fill: look.tab_fill,
            edge: Color::TRANSPARENT,
            radius: look.corners(R_BADGE),
        },
        SegStyle::Soft => super::slide::Mark::Pill {
            fill: look.tab_fill,
            edge: Color::TRANSPARENT,
            radius: look.corners(R_PILL),
        },
    };
    container(super::slide::slide(track, chosen, pill))
        .padding(3)
        .style(move |_| track_style(&look, style))
        .into()
}

/// The track under the segments: a fill with no edge.
pub fn track_style(look: &Look, style: SegStyle) -> container::Style {
    let fill = match style {
        _ if look.sharp() => Color::TRANSPARENT,
        SegStyle::Accent | SegStyle::Soft => look.p.surface,
        SegStyle::Quiet | SegStyle::Tinted => look.hover,
        SegStyle::Inset => super::look::mix(look.p.bg, look.p.well, 55.0),
    };
    container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: if style == SegStyle::Inset {
                R_CONTROL.into()
            } else {
                R_PILL.into()
            },
            ..Border::default()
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
        (true, ..) if look.sharp() => (
            Color::TRANSPARENT,
            look.open_colors((look.tab_fill, look.p.text)).1,
        ),
        // The sliding pill paints the chosen segment's fill and edge.
        (true, SegStyle::Accent, _) => (Color::TRANSPARENT, look.p.on_accent),
        (true, SegStyle::Tinted, _) => (Color::TRANSPARENT, look.accent_ink),
        (true, SegStyle::Quiet | SegStyle::Soft | SegStyle::Inset, _) => {
            (Color::TRANSPARENT, look.p.text)
        }
        (false, _, Hovered) => (look.hover, look.p.text),
        (false, _, Pressed) => (look.press, look.p.text),
        (false, _, Disabled) => (Color::TRANSPARENT, super::look::alpha(look.p.text2, 55.0)),
        _ => (Color::TRANSPARENT, look.p.text2),
    };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        text_color: ink,
        border: Border {
            radius: if style == SegStyle::Inset {
                R_BADGE.into()
            } else {
                R_PILL.into()
            },
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    }
}
