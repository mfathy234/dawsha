//! A chat message drawn as formatted text: paragraphs, headings, lists, quotes, rules, code with a copy button and
//! tables. Everything is drawn as text; a link only sends the message the caller gave it.

use super::glyph_fonts::settled;
use super::look::{alpha, Ink, Look};
use super::select_text::{Selecting, Words};
use super::{fonts, tokens};
use crate::chat_thread::matches;
use dawsha_chat::markdown::{is_web_link, Block, Inline, List};
use iced::font::{Style, Weight};
use iced::widget::text::{LineHeight, Span};
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Font, Length, Pixels};
use std::cell::Cell;

/// The room a list's marker takes, which nested lists indent by.
const MARKER: f32 = 22.0;
const BLOCK_GAP: f32 = tokens::SP2;

/// How big the words of a message are.
#[derive(Debug, Clone, Copy)]
pub struct Scale {
    pub size: f32,
    pub line: f32,
}

/// The agent's reply.
pub const REPLY: Scale = Scale {
    size: 14.0,
    line: 22.0,
};
/// What the person wrote, and quiet notes.
pub const PLAIN: Scale = Scale {
    size: 13.0,
    line: 20.0,
};

/// What find is looking for in one row: every match is tinted and one of them more strongly.
#[derive(Debug, Default)]
pub struct Marks {
    pub query: String,
    /// Which match of the row is the current one.
    pub current: Option<usize>,
    seen: Cell<usize>,
}

impl Marks {
    pub fn new(query: String, current: Option<usize>) -> Self {
        Self {
            query,
            current,
            seen: Cell::new(0),
        }
    }
}

/// Where a run of plain text is pressable: byte ranges and what pressing sends.
pub type Linker<'a, M> = dyn Fn(&str) -> Vec<(usize, usize, M)> + 'a;

/// What the drawing needs besides the blocks.
pub struct Ctx<'a, M> {
    pub look: &'a Look,
    pub ink: Ink,
    pub scale: Scale,
    /// The width a table may take before it scrolls sideways.
    pub room: f32,
    /// Whether the message takes the whole width; a bubble is only as wide as its words.
    pub fill: bool,
    pub links: &'a Linker<'a, M>,
    /// The message a web address sends.
    pub web: &'a dyn Fn(String) -> M,
    /// The message a link that is not a web address sends, when it can be opened.
    pub local: &'a dyn Fn(&str) -> Option<M>,
    /// The message that puts a text on the clipboard.
    pub copy: &'a dyn Fn(String) -> M,
    /// The picture of a diagram block, when it has one.
    pub diagram: &'a dyn Fn(&str, &str) -> Option<Element<'static, M>>,
    pub marks: &'a Marks,
    /// Where the row's text can be selected; None draws it as plain words.
    pub select: Option<&'a Selecting>,
}

impl<M> Clone for Ctx<'_, M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M> Copy for Ctx<'_, M> {}

/// One piece of text before it is split at links and matches.
struct Piece<'t, M> {
    text: &'t str,
    font: Font,
    size: f32,
    line: f32,
    ink: Ink,
    code: bool,
    link: Option<M>,
    plain: bool,
}

pub fn blocks<M: Clone + 'static>(ctx: &Ctx<'_, M>, blocks: &[Block]) -> Element<'static, M> {
    let mut body = Column::new().spacing(BLOCK_GAP);
    if ctx.fill {
        body = body.width(Length::Fill);
    }
    for (at, item) in blocks.iter().enumerate() {
        let element = block(ctx, item);
        if at > 0 && matches!(item, Block::Heading { .. }) {
            body = body.push(container(element).padding(iced::Padding::ZERO.top(tokens::SP1)));
        } else {
            body = body.push(element);
        }
    }
    body.into()
}

fn block<M: Clone + 'static>(ctx: &Ctx<'_, M>, item: &Block) -> Element<'static, M> {
    match item {
        Block::Paragraph(inline) => paragraph(ctx, inline, ctx.scale, false),
        Block::Heading { level, inline } => {
            if super::paper::on() {
                let share = super::typo::Role::Name.metrics().0 / 20.0;
                let size = [23.0, 21.0, 19.0][usize::from(*level).clamp(1, 3) - 1] * share;
                return paragraph(ctx, inline, Scale { size, line: 28.0 }, true);
            }
            let size = match level {
                1 => 17.0,
                2 => 15.5,
                _ => ctx.scale.size,
            };
            paragraph(ctx, inline, Scale { size, line: 24.0 }, true)
        }
        Block::Code {
            text,
            lang,
            unclosed,
        } => (!unclosed)
            .then(|| (ctx.diagram)(lang, text))
            .flatten()
            .unwrap_or_else(|| code(ctx, text)),
        Block::Quote(inner) => quote(ctx, inner),
        Block::Rule => rule(ctx.look),
        Block::List(found) => list(ctx, found),
        Block::Table(table) => super::chat_table::table(ctx, table),
    }
}

pub(super) fn rule<M: 'static>(look: &Look) -> Element<'static, M> {
    let color = look.line;
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..container::Style::default()
        })
        .into()
}

fn quote<M: Clone + 'static>(ctx: &Ctx<'_, M>, inner: &[Block]) -> Element<'static, M> {
    let quiet = Ctx {
        ink: Ink::Text2,
        ..*ctx
    };
    let color = ctx.look.line;
    let edge = container(Space::new())
        .width(Length::Fixed(2.0))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..container::Style::default()
        });
    row![edge, blocks(&quiet, inner)]
        .spacing(tokens::SP3)
        .height(Length::Shrink)
        .into()
}

fn list<M: Clone + 'static>(ctx: &Ctx<'_, M>, found: &List) -> Element<'static, M> {
    let mut body = Column::new().spacing(2);
    let mut number = found.start;
    for item in &found.items {
        let marker = if found.ordered {
            format!("{number}.")
        } else {
            "•".to_string()
        };
        number = number.saturating_add(1);
        let marker = iced::widget::text(marker)
            .size(ctx.scale.size)
            .line_height(LineHeight::Absolute(Pixels(ctx.scale.line)))
            .font(fonts::printed())
            .color(ctx.look.ink(ctx.ink));
        let mut inner = column![paragraph(ctx, &item.inline, ctx.scale, false)].spacing(2);
        for child in &item.children {
            inner = inner.push(list(ctx, child));
        }
        let marker = container(marker)
            .width(Length::Fixed(MARKER))
            .align_right(Length::Fixed(MARKER))
            .padding(iced::Padding::ZERO.right(6.0));
        body = body.push(if rtl(&item.inline) {
            row![inner, marker]
        } else {
            row![marker, inner]
        });
    }
    body.into()
}

fn code<M: Clone + 'static>(ctx: &Ctx<'_, M>, text: &str) -> Element<'static, M> {
    let look = *ctx.look;
    let piece = Piece {
        text,
        font: fonts::mono(),
        size: 12.0,
        line: 18.0,
        ink: Ink::Text2,
        code: false,
        link: None,
        plain: false,
    };
    let words = Words::new(spans(ctx, piece), ctx.select.and_then(Selecting::take)).fill();
    let block = container(words)
        .width(Length::Fill)
        .padding([tokens::SP2, tokens::SP3])
        .style(move |_| container::Style {
            background: Some(look.p.well.into()),
            border: iced::border::rounded(tokens::R_CONTROL),
            ..container::Style::default()
        });
    let button = super::icon_btn(
        ctx.look,
        super::icons::COPY,
        "Copy",
        super::IconSize::Sm,
        false,
        Some((ctx.copy)(text.to_string())),
    );
    iced::widget::hover(
        block,
        container(button)
            .align_right(Length::Fill)
            .padding(tokens::SP1),
    )
}

/// Whether the words start in a right-to-left script.
fn rtl(inline: &[Inline]) -> bool {
    inline
        .iter()
        .find_map(|part| match part {
            Inline::Text(text) | Inline::Link { text, .. } => {
                text.chars().find(|c| c.is_alphabetic())
            }
            Inline::Bold(inner) | Inline::Italic(inner) => rtl(inner).then_some('\u{0627}'),
            Inline::Code(_) => None,
        })
        .is_some_and(|c| ('\u{0590}'..='\u{08ff}').contains(&c))
}

fn paragraph<M: Clone + 'static>(
    ctx: &Ctx<'_, M>,
    inline: &[Inline],
    scale: Scale,
    heading: bool,
) -> Element<'static, M> {
    let mut font = fonts::printed();
    if heading {
        font = fonts::printed_medium();
    }
    let penned = heading && super::paper::on() && !rtl(inline);
    if penned {
        font = fonts::hand();
    }
    let mut out = Vec::new();
    gather(ctx, inline, scale, font, &mut out);
    if penned {
        let pen = ctx.look.accent_ink;
        out = out
            .into_iter()
            .map(|s| s.color(pen).underline(true))
            .collect();
    }
    if rtl(inline) {
        // The fill behind code lands on the wrong words of a right-to-left line.
        for code in out.iter_mut().filter(|s| s.font == Some(fonts::mono())) {
            code.highlight = None;
        }
    }
    let mut words = Words::new(out, ctx.select.and_then(Selecting::take));
    // Asking iced for right alignment shifts a one-line Arabic paragraph twice, so the block is moved instead.
    if rtl(inline) {
        let block = container(words);
        return if ctx.fill {
            block.align_right(Length::Fill).into()
        } else {
            block.into()
        };
    }
    if ctx.fill {
        words = words.fill();
    }
    words.into()
}

/// The spans of some inline text, for a paragraph or a table cell.
pub(super) fn gather<M: Clone + 'static>(
    ctx: &Ctx<'_, M>,
    inline: &[Inline],
    scale: Scale,
    font: Font,
    out: &mut Vec<Span<'static, M, Font>>,
) {
    for part in inline {
        let piece = |text, font, code, link, plain| Piece {
            text,
            font,
            size: scale.size,
            line: scale.line,
            ink: ctx.ink,
            code,
            link,
            plain,
        };
        match part {
            Inline::Text(text) => out.extend(spans(ctx, piece(text, font, false, None, true))),
            Inline::Code(text) => {
                let mut small = piece(text, fonts::mono(), true, None, true);
                small.size = scale.size - 2.0;
                out.extend(spans(ctx, small));
            }
            Inline::Link { text, url } => {
                let link = if is_web_link(url) {
                    Some((ctx.web)(url.clone()))
                } else {
                    (ctx.local)(url)
                };
                let plain = link.is_none();
                out.extend(spans(ctx, piece(text, font, false, link, plain)));
            }
            Inline::Bold(inner) => {
                let bold = settled(Font {
                    weight: Weight::Bold,
                    ..font
                });
                gather(ctx, inner, scale, bold, out);
            }
            Inline::Italic(inner) => {
                let slanted = Font {
                    style: Style::Italic,
                    ..font
                };
                gather(ctx, inner, scale, slanted, out);
            }
        }
    }
}

/// A run split where its links and find matches begin and end.
fn spans<M: Clone + 'static>(ctx: &Ctx<'_, M>, piece: Piece<'_, M>) -> Vec<Span<'static, M, Font>> {
    let text = piece.text;
    let links = if piece.plain {
        (ctx.links)(text)
    } else {
        Vec::new()
    };
    let found = matches(text, &ctx.marks.query);
    let first = ctx.marks.seen.get();
    ctx.marks.seen.set(first + found.len());
    let mut cuts = vec![0, text.len()];
    cuts.extend(links.iter().flat_map(|(start, end, _)| [*start, *end]));
    cuts.extend(found.iter().flat_map(|(start, end)| [*start, *end]));
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter_map(|cut| {
            let (start, end) = (cut[0], cut[1]);
            let part = text.get(start..end)?;
            let link = piece.link.clone().or_else(|| {
                links
                    .iter()
                    .find(|(from, to, _)| *from <= start && end <= *to)
                    .map(|(_, _, message)| message.clone())
            });
            let matched = found
                .iter()
                .position(|(from, to)| *from <= start && end <= *to);
            Some(span(ctx, &piece, part, link, matched.map(|at| first + at)))
        })
        .collect()
}

fn span<M: Clone + 'static>(
    ctx: &Ctx<'_, M>,
    piece: &Piece<'_, M>,
    part: &str,
    link: Option<M>,
    matched: Option<usize>,
) -> Span<'static, M, Font> {
    let look = ctx.look;
    let mut font = piece.font;
    if !piece.code && part.chars().any(|c| ('\u{0600}'..='\u{08ff}').contains(&c)) {
        font = fonts::with_family(font, fonts::arabic());
    }
    let color = if link.is_some() {
        look.accent_ink
    } else {
        look.ink(piece.ink)
    };
    let mut out = Span::new(part.to_string())
        .size(piece.size)
        .line_height(LineHeight::Absolute(Pixels(piece.line)))
        .font(font)
        .color(color);
    if piece.code {
        out = out
            .background(look.hover)
            .border(iced::border::rounded(tokens::R_MICRO));
    }
    if let Some(at) = matched {
        let strength = if ctx.marks.current == Some(at) {
            65.0
        } else {
            30.0
        };
        out = out.background(alpha(look.p.needs, strength));
    }
    match link {
        Some(link) => out.underline(true).link(link),
        None => out,
    }
}
