//! SQL colouring for the query editor, with Dawsha 1's token colours.
//!
//! Every line is scanned for what stays open across lines; colours are made only for the
//! lines on screen, so a long statement does not slow typing.

use super::look::Look;
use super::typo::Role;
use iced::advanced::text::highlighter::{Format, Highlighter};
use iced::widget::{rich_text, span};
use iced::{Color, Element, Font, Theme};
use std::ops::Range;

/// The dialect's reserved words (the released editor's list).
const KEYWORDS: &str = "absolute action add after all allocate alter and any are as asc assertion at authorization \
    before begin between both breadth by call cascade cascaded case cast catalog check close collate \
    collation column commit condition connect connection constraint constraints constructor continue \
    corresponding count create cross cube current current_date current_default_transform_group \
    current_transform_group_for_type current_path current_role current_time current_timestamp \
    current_user cursor cycle data day deallocate declare default deferrable deferred delete depth \
    deref desc describe descriptor deterministic diagnostics disconnect distinct do domain drop \
    dynamic each else elseif end end-exec equals escape except exception exec execute exists exit \
    external fetch first for foreign found from free full function general get global go goto grant \
    group grouping handle having hold hour identity if immediate in indicator initially inner inout \
    input insert intersect into is isolation join key language last lateral leading leave left level \
    like limit local localtime localtimestamp locator loop map match method minute modifies module \
    month names natural nesting new next no none not of old on only open option or order ordinality \
    out outer output overlaps pad parameter partial path prepare preserve primary prior privileges \
    procedure public read reads recursive redo ref references referencing relative release repeat \
    resignal restrict result return returns revoke right role rollback rollup routine row rows \
    savepoint schema scroll search second section select session session_user set sets signal \
    similar size some space specific specifictype sql sqlexception sqlstate sqlwarning start state \
    static system_user table temporary then timezone_hour timezone_minute to trailing transaction \
    translation treat trigger under undo union unique unnest until update usage user using value \
    values view when whenever where while with without work write year zone true false null";
/// The dialect's type names.
const TYPES: &str = "array binary bit boolean char character clob date decimal double float int integer interval \
    large national nchar nclob numeric object precision real smallint time timestamp varchar varying";

/// The editor's own colours and token colours for one theme kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Behind the text.
    pub background: Color,
    /// Plain text and the caret.
    pub foreground: Color,
    /// Line numbers.
    pub gutter: Color,
    /// Selected text.
    pub selection: Color,
    /// Reserved words.
    pub keyword: Color,
    /// Type names.
    pub kind: Color,
    /// Strings and quoted names.
    pub string: Color,
    /// Comments.
    pub comment: Color,
    /// Numbers.
    pub number: Color,
    /// Operators and brackets.
    pub punctuation: Color,
}

fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

/// The theme's own colours when it has them, else the released ones.
pub fn palette(look: &Look) -> Palette {
    let shared = shared(look.light);
    let own = look.p.lantern.and_then(|l| l.member.code(look.light));
    own.map_or(shared, |own| Palette {
        background: look.p.well,
        foreground: look.p.text,
        gutter: look.p.text3,
        selection: look.p.selection,
        keyword: own.keyword,
        kind: own.kind,
        string: own.string,
        comment: own.comment,
        number: own.number,
        punctuation: look.p.text,
    })
}

/// The released palette: Dark+ for dark themes, Light+ for light ones.
fn shared(light: bool) -> Palette {
    let comment = |value| Color {
        a: 0.8,
        ..rgb(value)
    };
    if light {
        Palette {
            background: rgb(0x00ff_ffff),
            foreground: rgb(0),
            gutter: rgb(0x0023_7893),
            selection: rgb(0x00ad_d6ff),
            keyword: rgb(0x0000_00ff),
            kind: rgb(0x0026_7f99),
            string: rgb(0x00a3_1515),
            comment: comment(0x0000_8000),
            number: rgb(0x0009_8658),
            punctuation: rgb(0),
        }
    } else {
        Palette {
            background: rgb(0x001e_1e1e),
            foreground: rgb(0x00d4_d4d4),
            gutter: rgb(0x0085_8585),
            selection: rgb(0x0026_4f78),
            keyword: rgb(0x0056_9cd6),
            kind: rgb(0x004e_c9b0),
            string: rgb(0x00ce_9178),
            comment: comment(0x006a_9955),
            number: rgb(0x00b5_cea8),
            punctuation: rgb(0x00d4_d4d4),
        }
    }
}

/// Which lines to colour, and in which colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The first line on screen.
    pub first: usize,
    /// The line after the last one on screen.
    pub end: usize,
    /// The theme's colours.
    pub colours: Palette,
}

/// What is still open at the end of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    Nothing,
    Comment,
    Quote(u8),
}

/// The highlighter of the query editor.
#[derive(Debug)]
pub struct SqlHighlighter {
    settings: Settings,
    /// What was open at the start of each line seen so far.
    states: Vec<Open>,
    line: usize,
}

/// The end of a quoted run that starts at `from`, and whether it closed on this line.
fn closing(bytes: &[u8], from: usize, quote: u8) -> (usize, bool) {
    let mut at = from;
    while let Some(byte) = bytes.get(at) {
        if *byte == quote {
            if bytes.get(at + 1) != Some(&quote) {
                return (at + 1, true);
            }
            at += 1;
        }
        at += 1;
    }
    (bytes.len(), false)
}

fn comment_end(bytes: &[u8], from: usize) -> (usize, bool) {
    let found = bytes
        .get(from..)
        .and_then(|rest| rest.windows(2).position(|pair| pair == b"*/"));
    found.map_or((bytes.len(), false), |at| (from + at + 2, true))
}

fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

fn listed(list: &str, word: &str) -> bool {
    list.split_whitespace()
        .any(|known| known.eq_ignore_ascii_case(word))
}

/// The colour of the word or number in `text`, if it has one.
fn word_colour(text: &str, colours: &Palette) -> Option<Color> {
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        Some(colours.number)
    } else if listed(KEYWORDS, text) {
        Some(colours.keyword)
    } else if listed(TYPES, text) {
        Some(colours.kind)
    } else {
        None
    }
}

/// Reads one line from what was open before it; spans are made only when `paint` is given.
fn scan(line: &str, mut open: Open, paint: Option<&Palette>) -> (Open, Vec<(Range<usize>, Color)>) {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let byte = bytes[at];
        let next = bytes.get(at + 1).copied();
        let colour = if open == Open::Comment || (byte == b'/' && next == Some(b'*')) {
            let from = if open == Open::Comment { at } else { at + 2 };
            let (end, closed) = comment_end(bytes, from);
            at = end;
            open = if closed { Open::Nothing } else { Open::Comment };
            paint.map(|p| p.comment)
        } else if let Open::Quote(quote) = open {
            let (end, closed) = closing(bytes, at, quote);
            at = end;
            open = if closed { Open::Nothing } else { open };
            paint.map(|p| p.string)
        } else if byte == b'-' && next == Some(b'-') {
            at = bytes.len();
            paint.map(|p| p.comment)
        } else if matches!(byte, b'\'' | b'"' | b'`') {
            let (end, closed) = closing(bytes, at + 1, byte);
            at = end;
            open = if closed {
                Open::Nothing
            } else {
                Open::Quote(byte)
            };
            paint.map(|p| p.string)
        } else if word_byte(byte) {
            while bytes
                .get(at)
                .is_some_and(|b| word_byte(*b) || *b == b'.' && byte.is_ascii_digit())
            {
                at += 1;
            }
            paint.and_then(|p| word_colour(line.get(start..at)?, p))
        } else {
            at += 1;
            paint
                .filter(|_| !byte.is_ascii_whitespace())
                .map(|p| p.punctuation)
        };
        if let Some(colour) = colour {
            spans.push((start..at, colour));
        }
    }
    (open, spans)
}

impl Highlighter for SqlHighlighter {
    type Settings = Settings;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Color)>;

    fn new(settings: &Settings) -> Self {
        Self {
            settings: *settings,
            states: vec![Open::Nothing],
            line: 0,
        }
    }

    fn update(&mut self, settings: &Settings) {
        let first = if settings.colours == self.settings.colours {
            settings.first.min(self.settings.first)
        } else {
            0
        };
        self.settings = *settings;
        self.change_line(first);
    }

    fn change_line(&mut self, line: usize) {
        self.line = self.line.min(line).min(self.states.len() - 1);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let colours = self.settings.colours;
        let shown = (self.settings.first..self.settings.end).contains(&self.line);
        let before = self.states.get(self.line).copied().unwrap_or(Open::Nothing);
        let (after, spans) = scan(line, before, shown.then_some(&colours));
        self.line += 1;
        self.states.truncate(self.line);
        self.states.push(after);
        spans.into_iter()
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

/// Statements written out with the editor's colours, one paragraph each.
pub fn preview<'a, M: 'a>(look: &Look, sql: &str, failed: bool) -> Element<'a, M> {
    let colours = palette(look);
    let (size, _, font) = Role::MonoSm.metrics();
    let plain = if failed { look.p.err } else { look.p.text };
    let mut spans = Vec::new();
    let mut open = Open::Nothing;
    for (number, line) in sql.split('\n').enumerate() {
        if number > 0 {
            spans.push(span::<(), Font>("\n"));
        }
        let (after, coloured) = scan(line, open, (!failed).then_some(&colours));
        open = after;
        let mut at = 0;
        for (range, colour) in coloured {
            let between = line.get(at..range.start).unwrap_or_default();
            spans.push(span(between.to_owned()).color(plain));
            let text = line.get(range.clone()).unwrap_or_default();
            let colour = if colour == colours.punctuation {
                plain
            } else {
                colour
            };
            spans.push(span(text.to_owned()).color(colour));
            at = range.end;
        }
        spans.push(span(line.get(at..).unwrap_or_default().to_owned()).color(plain));
    }
    rich_text(spans).font(font).size(size).into()
}

/// The text format of one coloured span.
pub fn format(colour: &Color, _: &Theme) -> Format<Font> {
    Format {
        color: Some(*colour),
        font: None,
    }
}
