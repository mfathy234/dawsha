//! The type scale: every piece of text on a screen is one of these roles.

use super::fonts;
use super::look::{Ink, Look};
use iced::advanced::text::{Alignment, Paragraph as _, Renderer as TextRenderer, Shaping};
use iced::alignment::Vertical;
use iced::widget::text::{Fragment, IntoFragment, LineHeight, Wrapping};
use iced::widget::{text, Text};
use iced::{Color, Element, Font, Length, Pixels, Size};
use std::cell::RefCell;
use std::collections::HashMap;

/// A text role from the design's type scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// 40/40 semibold: the one big number in an anchor card.
    MetricXl,
    /// 32/40 semibold: Home's status line.
    Hero,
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
    /// 13/20 semibold: the name of a pane, a project or a card; handwritten and larger on Notebook.
    Name,
    /// 13/20 regular: default text.
    Body,
    /// 13/20 medium: the name of a part of a page; handwritten and larger on Notebook and the boards.
    Head,
    /// 13/20 regular: the name of a page in a side menu; handwritten and larger on Notebook and the boards.
    Nav,
    /// 13/20 medium: buttons, tabs and field labels.
    Label,
    /// 13/20 medium: what is pressed; capitals on Front page.
    Action,
    /// 11/14 medium: the word under a side panel tab's icon; capitals on Front page.
    Tab,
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
        if let Some(set) = fonts::set_type(self) {
            return set;
        }
        match self.handwritten() {
            Some((size, line)) => (size, line, fonts::hand()),
            None => {
                let (size, line, font) = self.printed();
                let size = match self {
                    Role::Mono | Role::MonoSm => size,
                    _ => fonts::penned(size),
                };
                (size, line, font)
            }
        }
    }

    /// Size and line height of a title written by hand on Notebook. The face is small for its size.
    fn handwritten(self) -> Option<(f32, f32)> {
        super::paper::pen().filter(|_| !super::paper::sharp())?;
        let share = fonts::hand_share();
        let (size, line): (f32, f32) = match self {
            Role::Hero => (38.0, 40.0),
            Role::Display => (32.0, 32.0),
            Role::PageTitle => (26.0, 28.0),
            Role::DialogTitle => (21.0, 24.0),
            Role::SectionTitle | Role::Name => (20.0, 20.0),
            Role::CardTitle | Role::Head | Role::Nav => (18.0, 20.0),
            _ => return None,
        };
        Some(((size * share).round(), line))
    }

    /// [`Role::metrics`] for `content`: Arabic keeps the printed size, as the handwriting has no Arabic letters.
    fn metrics_of(self, content: &str) -> (f32, f32, Font) {
        let (size, line, font) = self.metrics();
        if super::paper::on() && content.chars().any(is_arabic) {
            return (self.printed().0, line, fonts::arabic());
        }
        (size, line, font_for(content, font))
    }

    fn printed(self) -> (f32, f32, Font) {
        match self {
            Role::MetricXl => (40.0, 40.0, fonts::ui_semi()),
            Role::Hero => (32.0, 40.0, fonts::ui_semi()),
            Role::Display => (28.0, 32.0, fonts::ui_semi()),
            Role::PageTitle => (20.0, 28.0, fonts::ui_semi()),
            Role::DialogTitle => (16.0, 24.0, fonts::ui_semi()),
            Role::SectionTitle => (14.0, 20.0, fonts::ui_semi()),
            Role::CardTitle | Role::Name => (13.0, 20.0, fonts::ui_semi()),
            Role::Body | Role::Nav => (13.0, 20.0, fonts::ui()),
            Role::Label | Role::Action | Role::Head => (13.0, 20.0, fonts::ui_medium()),
            Role::Secondary => (12.0, 16.0, fonts::ui()),
            Role::Caption | Role::Tab => (11.0, 14.0, fonts::ui_medium()),
            Role::Mono => (13.0, 20.0, fonts::mono()),
            Role::MonoSm => (12.0, 16.0, fonts::mono()),
        }
    }

    /// The ink a role uses unless the caller picks another.
    pub fn default_ink(self) -> Ink {
        match self {
            Role::Secondary | Role::MonoSm => Ink::Text2,
            Role::Caption | Role::Tab => Ink::Text3,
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
    let content = content.into_fragment();
    let (size, line, font) = role.metrics_of(&content);
    // A section's title is written with the pen's own ink, or the chalk kept for titles.
    let color = match (role, ink) {
        (Role::SectionTitle, Ink::Text) if look.paper() => look.title_ink(),
        (Role::Head | Role::DialogTitle, Ink::Text) if look.pixel() => look.title_ink(),
        _ => look.ink(ink),
    };
    text(content)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(font)
        .color(color)
}

/// The font `content` is drawn in: the Arabic face when it holds Arabic, otherwise `font`.
pub(crate) fn font_for(content: &str, font: Font) -> Font {
    if content.chars().any(is_arabic) {
        fonts::arabic()
    } else {
        font
    }
}

fn is_arabic(character: char) -> bool {
    ('\u{0600}'..='\u{06ff}').contains(&character)
        || ('\u{0750}'..='\u{077f}').contains(&character)
        || ('\u{08a0}'..='\u{08ff}').contains(&character)
}

/// `content` marked left-to-right, so a line that starts with Arabic keeps its place and order.
pub fn ltr(content: &str) -> String {
    format!("\u{200E}{content}")
}

/// Whether the first letter of `content` belongs to a right-to-left script.
fn starts_rtl(content: &str) -> bool {
    content
        .chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| is_arabic(c) || is_hebrew(c))
}

fn is_hebrew(character: char) -> bool {
    ('\u{0590}'..='\u{05ff}').contains(&character)
}

/// A one-line name that starts in a right-to-left script would turn the whole line round
/// ("فواتير.md" read as "md.فواتير"), so it is marked left-to-right.
fn anchored<'a>(content: impl IntoFragment<'a>) -> Fragment<'a> {
    let content = content.into_fragment();
    if starts_rtl(&content) {
        Fragment::Owned(ltr(&content))
    } else {
        content
    }
}

/// A right-to-left name set inside other words, kept together so the words around it keep their order.
pub fn isolate(name: &str) -> String {
    if name.chars().any(|c| is_arabic(c) || is_hebrew(c)) {
        format!("\u{2068}{name}\u{2069}")
    } else {
        name.to_owned()
    }
}

/// A name kept in its own place when words follow it: without the mark after it, a number that comes next is drawn
/// inside the Arabic name ("hour-5").
pub fn joined(name: &str) -> String {
    format!("\u{200E}{name}\u{200E}")
}

/// `text` cut to at most `max_chars` characters, ending in "…" when it is longer. Cuts only between
/// characters, so a multi-byte or Arabic character is never split.
pub fn fit_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let end = text
        .char_indices()
        .nth(keep)
        .map_or(text.len(), |(at, _)| at);
    format!("{}…", &text[..end])
}

/// The most measured texts remembered; all are forgotten when there is no room for another.
const MEASURED_MAX: usize = 4096;
/// A longer text is measured every time, so what is remembered stays small.
const MEASURED_LONGEST: usize = 256;

/// The size, line height and font of a measurement: with the text, everything its width depends on.
type Face = (u32, u32, Font);

#[derive(Default)]
struct Measured {
    widths: HashMap<Face, HashMap<String, f32>>,
    count: usize,
}

thread_local! {
    static MEASURED: RefCell<Measured> = RefCell::default();
}

/// The width of `content` on one line in `role`, measured with the font it is drawn in.
pub fn text_width(content: &str, role: Role, font: Option<Font>) -> f32 {
    let (size, line, own) = role.metrics_of(content);
    let font = font.unwrap_or(own);
    let face = (size.to_bits(), line.to_bits(), font);
    let held = MEASURED.with_borrow(|held| held.widths.get(&face)?.get(content).copied());
    if let Some(width) = held {
        return width;
    }
    let width = <iced::Renderer as TextRenderer>::Paragraph::with_text(iced::advanced::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: LineHeight::Absolute(Pixels(line)),
        font,
        align_x: Alignment::Default,
        align_y: Vertical::Top,
        shaping: Shaping::default(),
        wrapping: Wrapping::None,
    })
    .min_width();
    if content.len() <= MEASURED_LONGEST {
        MEASURED.with_borrow_mut(|held| {
            if held.count >= MEASURED_MAX {
                *held = Measured::default();
            }
            held.count += 1;
            let widths = held.widths.entry(face).or_default();
            widths.insert(content.to_string(), width);
        });
    }
    width
}

/// `content` cut with "…" to the longest start that fits in `width` pixels; unchanged when all of it fits.
pub fn fit_width(content: &str, width: f32, role: Role, font: Option<Font>) -> String {
    let count = content.chars().count();
    // No character is wider than this, so a short title needs no measuring.
    let widest = role.metrics().0 * 1.5;
    if count as f32 * widest <= width || text_width(content, role, font) <= width {
        return content.to_string();
    }
    let (mut fits, mut over) = (1, count);
    while over.saturating_sub(fits) > 1 {
        let middle = (fits + over) / 2;
        if text_width(&fit_text(content, middle), role, font) <= width {
            fits = middle;
        } else {
            over = middle;
        }
    }
    fit_text(content, fits)
}

/// One line in `color` that takes the width it is given and ends in an ellipsis when the words are longer.
pub fn fitted<'a, M: 'a>(look: &Look, role: Role, color: Color, content: String) -> Element<'a, M> {
    let look = *look;
    let height = role.metrics().1;
    iced::widget::responsive(move |size| {
        let shown = fit_width(&content, size.width, role, None);
        line(&look, role, Ink::Text, shown).color(color).into()
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

/// One line of text in `role` that never wraps (labels inside controls).
pub fn line<'a>(look: &Look, role: Role, ink: Ink, content: impl IntoFragment<'a>) -> Text<'a> {
    tc(look, role, ink, anchored(content)).wrapping(Wrapping::None)
}

/// One line in `role` that takes its colour from the control it sits in, so it eases with the control's state.
pub fn plain<'a>(role: Role, content: impl IntoFragment<'a>) -> Text<'a> {
    let content = anchored(content);
    let (size, line, font) = role.metrics_of(&content);
    text(content)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(font)
        .wrapping(Wrapping::None)
}

/// One line that takes the width it is given and ends in "…" when the words are longer than that.
pub fn fill_line<'a, M: 'a>(
    look: &Look,
    role: Role,
    ink: Ink,
    content: String,
) -> iced::Element<'a, M> {
    let look = *look;
    let height = role.metrics().1;
    iced::widget::responsive(move |size| {
        line(
            &look,
            role,
            ink,
            fit_width(&content, size.width, role, None),
        )
        .into()
    })
    .height(iced::Length::Fixed(height))
    .into()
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

/// `content` cut with an ellipsis so it takes at most `lines` lines of `role` text in `width` pixels.
pub fn clamp_lines(content: &str, role: Role, width: f32, lines: u8) -> String {
    let (size, line, role_font) = role.metrics();
    let fits = |shown: &str| {
        <iced::Renderer as TextRenderer>::Paragraph::with_text(iced::advanced::Text {
            content: shown,
            bounds: Size::new(width, f32::INFINITY),
            size: Pixels(size),
            line_height: LineHeight::Absolute(Pixels(line)),
            font: font_for(shown, role_font),
            align_x: Alignment::Default,
            align_y: Vertical::Top,
            shaping: Shaping::default(),
            wrapping: Wrapping::Word,
        })
        .min_bounds()
        .height
            <= line * f32::from(lines) + 0.5
    };
    if fits(content) {
        return content.to_string();
    }
    let (mut kept, mut over) = (1, content.chars().count());
    while over - kept > 1 {
        let middle = (kept + over) / 2;
        if fits(&fit_text(content, middle)) {
            kept = middle;
        } else {
            over = middle;
        }
    }
    fit_text(content, kept)
}
