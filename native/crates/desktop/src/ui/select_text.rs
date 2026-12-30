//! A block of formatted words that can show part of itself selected. It draws; [`super::select_area`] handles the
//! pointer.

use super::look::{alpha, Look};
use super::select_hit::selected_rects;
use super::{fonts, typo::Role};
use crate::chat_select::Pos;
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Paragraph as _, Span};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{self, Operation, Widget};
use iced::advanced::{mouse, renderer};
use iced::widget::text::{Alignment, LineHeight, Shaping, Style, Wrapping};
use iced::{Color, Element, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};
use std::cell::Cell;

/// Numbers one row's blocks while it is drawn and gives each its share of the selection.
#[derive(Debug, Default)]
pub struct Selecting {
    range: Option<(Pos, Pos)>,
    tint: Color,
    row: Cell<usize>,
    part: Cell<usize>,
}

/// Where one block stands in the thread and which of its bytes are selected.
#[derive(Debug, Clone, Copy)]
pub struct Mine {
    pub row: usize,
    pub part: usize,
    pub selected: Option<(usize, usize)>,
    pub tint: Color,
}

impl Selecting {
    pub fn new(range: Option<(Pos, Pos)>, look: &Look) -> Self {
        Self {
            range,
            tint: alpha(look.p.accent, 35.0),
            ..Self::default()
        }
    }

    pub fn row(&self, row: usize) {
        self.row.set(row);
        self.part.set(0);
    }

    pub fn take(&self) -> Option<Mine> {
        let (row, part) = (self.row.get(), self.part.get());
        self.part.set(part + 1);
        let selected = self.range.and_then(|(from, to)| {
            let here = (row, part);
            if here < (from.row, from.part) || here > (to.row, to.part) {
                return None;
            }
            let start = if here == (from.row, from.part) {
                from.at
            } else {
                0
            };
            let end = if here == (to.row, to.part) {
                to.at
            } else {
                usize::MAX
            };
            Some((start, end))
        });
        Some(Mine {
            row,
            part,
            selected,
            tint: self.tint,
        })
    }
}

/// What the area reads of a drawn block.
pub struct State<M> {
    pub(super) spans: Vec<Span<'static, M, Font>>,
    pub(super) paragraph: Paragraph,
    pub text: String,
    pub mine: Option<Mine>,
}

pub struct Words<M> {
    spans: Vec<Span<'static, M, Font>>,
    mine: Option<Mine>,
    width: Length,
}

impl<M> Words<M> {
    pub fn new(spans: Vec<Span<'static, M, Font>>, mine: Option<Mine>) -> Self {
        Self {
            spans,
            mine,
            width: Length::Shrink,
        }
    }

    pub fn fill(mut self) -> Self {
        self.width = Length::Fill;
        self
    }
}

/// A log's plain words, such as a notice.
pub fn line<'a, M: Clone + 'static>(
    look: &Look,
    ink: super::Ink,
    words: String,
    mine: Option<Mine>,
) -> Element<'a, M> {
    let (size, line, font) = Role::Body.metrics();
    let arabic = words
        .chars()
        .any(|c| ('\u{0600}'..='\u{08ff}').contains(&c));
    let font = if arabic {
        fonts::with_family(font, fonts::arabic())
    } else {
        font
    };
    plain(words, (size, line), font, look.ink(ink), mine)
}

/// What a command printed, in the mono face.
pub fn code<'a, M: Clone + 'static>(
    look: &Look,
    words: String,
    mine: Option<Mine>,
) -> Element<'a, M> {
    let (size, line, font) = Role::MonoSm.metrics();
    plain(words, (size, line), font, look.ink(super::Ink::Text2), mine)
}

fn plain<'a, M: Clone + 'static>(
    words: String,
    (size, line): (f32, f32),
    font: Font,
    color: Color,
    mine: Option<Mine>,
) -> Element<'a, M> {
    let span = Span::new(words)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .font(font)
        .color(color);
    Words::new(vec![span], mine).fill().into()
}

impl<M: Clone + 'static> Widget<M, Theme, Renderer> for Words<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<M>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<M> {
            spans: Vec::new(),
            paragraph: Paragraph::default(),
            text: String::new(),
            mine: None,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State<M>>();
        state.mine = self.mine;
        layout::sized(limits, self.width, Length::Shrink, |limits| {
            let text = |content| iced::advanced::Text {
                content,
                bounds: limits.max(),
                size: Pixels(14.0),
                line_height: LineHeight::default(),
                font: fonts::printed(),
                align_x: Alignment::Default,
                align_y: iced::alignment::Vertical::Top,
                shaping: Shaping::Advanced,
                wrapping: Wrapping::WordOrGlyph,
            };
            if state.spans != self.spans {
                state.paragraph = Paragraph::with_spans(text(self.spans.as_slice()));
                state.text = self.spans.iter().map(|span| span.text.as_ref()).collect();
                state.spans.clone_from(&self.spans);
            } else {
                let same = iced::advanced::Text {
                    content: (),
                    bounds: limits.max(),
                    size: Pixels(14.0),
                    line_height: LineHeight::default(),
                    font: fonts::printed(),
                    align_x: Alignment::Default,
                    align_y: iced::alignment::Vertical::Top,
                    shaping: Shaping::Advanced,
                    wrapping: Wrapping::WordOrGlyph,
                };
                match state.paragraph.compare(same) {
                    text::Difference::None => {}
                    text::Difference::Bounds => state.paragraph.resize(limits.max()),
                    text::Difference::Shape => {
                        state.paragraph = Paragraph::with_spans(text(self.spans.as_slice()));
                    }
                }
            }
            state.paragraph.min_bounds()
        })
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let state = tree.state.downcast_mut::<State<M>>();
        operation.custom(None, layout.bounds(), state);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        if !layout.bounds().intersects(viewport) {
            return;
        }
        let state = tree.state.downcast_ref::<State<M>>();
        let shift = layout.position() - Point::ORIGIN;
        for (index, span) in self.spans.iter().enumerate() {
            if span.highlight.is_none() && !span.underline {
                continue;
            }
            for bounds in state.paragraph.span_bounds(index) {
                if let Some(highlight) = span.highlight {
                    let quad = renderer::Quad {
                        bounds: bounds + shift,
                        border: highlight.border,
                        ..renderer::Quad::default()
                    };
                    renderer.fill_quad(quad, highlight.background);
                }
                if span.underline {
                    let size = span.size.map_or(14.0, |size| size.0);
                    let line = span
                        .line_height
                        .unwrap_or_default()
                        .to_absolute(Pixels(size))
                        .0;
                    let baseline = bounds.y + size + (line - size) / 2.0 - size * 0.08;
                    let under = Rectangle::new(
                        Point::new(bounds.x, baseline),
                        Size::new(bounds.width, 1.0),
                    );
                    let quad = renderer::Quad {
                        bounds: under + shift,
                        ..renderer::Quad::default()
                    };
                    renderer.fill_quad(quad, span.color.unwrap_or(defaults.text_color));
                }
            }
        }
        let chosen = self.mine.and_then(|mine| Some((mine.selected?, mine.tint)));
        if let Some(((from, to), tint)) = chosen {
            for bounds in selected_rects(&state.paragraph, &state.text, from, to) {
                let quad = renderer::Quad {
                    bounds: bounds + shift,
                    ..renderer::Quad::default()
                };
                renderer.fill_quad(quad, tint);
            }
        }
        widget::text::draw(
            renderer,
            defaults,
            layout.bounds(),
            &state.paragraph,
            Style::default(),
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some(point) = cursor.position_in(layout.bounds()) else {
            return mouse::Interaction::None;
        };
        let state = tree.state.downcast_ref::<State<M>>();
        if state.link(point).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Text
        }
    }
}

impl<'a, M: Clone + 'static> From<Words<M>> for Element<'a, M> {
    fn from(words: Words<M>) -> Self {
        Element::new(words)
    }
}
