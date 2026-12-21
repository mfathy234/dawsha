//! The type scale: every piece of text on a screen is one of these roles.

use super::fonts;
use super::look::{Ink, Look};
use iced::widget::text::{IntoFragment, LineHeight, Wrapping};
use iced::widget::{text, Text};
use iced::{Font, Pixels};

/// A text role from the design's type scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// 40/40 semibold: the one big number in an anchor card.
    MetricXl,
    /// 28/32 semibold: the Home greeting and tile values.
    Display,
    /// 20/28 semibold: page headers.
    PageTitle,
    /// 16/24 semibold: dialog, popover and empty-state titles.
    DialogTitle,
    /// 14/20 semibold: section headings.
    SectionTitle,
    /// 13/20 semibold: card heads and list-row titles.
    CardTitle,
    /// 13/20 regular: default text.
    Body,
    /// 13/20 medium: buttons, nav, tabs and field labels.
    Label,
    /// 12/16 regular: second lines, help text and footers.
    Secondary,
    /// 11/14 medium: small chips, counters, hints and column heads.
    Caption,
    /// 13/20 mono: paths, ports, code and branches.
    Mono,
    /// 12/16 mono: pane footers and status bars.
    MonoSm,
}

impl Role {
    /// Size, line height and font of this role.
    pub fn metrics(self) -> (f32, f32, Font) {
        match self {
            Role::MetricXl => (40.0, 40.0, fonts::ui_semi()),
            Role::Display => (28.0, 32.0, fonts::ui_semi()),
            Role::PageTitle => (20.0, 28.0, fonts::ui_semi()),
            Role::DialogTitle => (16.0, 24.0, fonts::ui_semi()),
            Role::SectionTitle => (14.0, 20.0, fonts::ui_semi()),
            Role::CardTitle => (13.0, 20.0, fonts::ui_semi()),
            Role::Body => (13.0, 20.0, fonts::ui()),
            Role::Label => (13.0, 20.0, fonts::ui_medium()),
            Role::Secondary => (12.0, 16.0, fonts::ui()),
            Role::Caption => (11.0, 14.0, fonts::ui_medium()),
            Role::Mono => (13.0, 20.0, fonts::mono()),
            Role::MonoSm => (12.0, 16.0, fonts::mono()),
        }
    }

    /// The ink a role uses unless the caller picks another.
    pub fn default_ink(self) -> Ink {
        match self {
            Role::Secondary | Role::MonoSm => Ink::Text2,
            Role::Caption => Ink::Text3,
            _ => Ink::Text,
        }
    }
}

/// Text in `role`, in the role's usual colour.
pub fn t<'a>(look: &Look, role: Role, content: impl IntoFragment<'a>) -> Text<'a> {
    tc(look, role, role.default_ink(), content)
}

/// Text in `role` and `ink`.
pub fn tc<'a>(look: &Look, role: Role, ink: Ink, content: impl IntoFragment<'a>) -> Text<'a> {
    let (size, line, font) = role.metrics();
    let content = content.into_fragment();
    let font = if content.chars().any(is_arabic) {
        fonts::arabic()
    } else {
        font
    };
    text(content)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(font)
        .color(look.ink(ink))
}

fn is_arabic(character: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&character)
        || ('\u{0750}'..='\u{077f}').contains(&character)
        || ('\u{08a0}'..='\u{08ff}').contains(&character)
}

/// One line of text in `role` that never wraps (labels inside controls).
pub fn line<'a>(look: &Look, role: Role, ink: Ink, content: impl IntoFragment<'a>) -> Text<'a> {
    tc(look, role, ink, content).wrapping(Wrapping::None)
}

/// One line in `role` that takes its colour from the control it sits in, so it eases with the control's state.
pub fn plain<'a>(role: Role, content: impl IntoFragment<'a>) -> Text<'a> {
    let (size, line, font) = role.metrics();
    text(content)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(font)
        .wrapping(Wrapping::None)
}

/// Preview text at a chosen pixel size and typeface, while keeping the shared line-height rules.
pub fn sample<'a>(
    look: &Look,
    role: Role,
    font: Font,
    size: f32,
    content: impl IntoFragment<'a>,
) -> Text<'a> {
    text(content)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(size * 1.5)))
        .font(font)
        .color(look.ink(role.default_ink()))
}
