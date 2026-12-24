//! Syntax highlighting as styled spans per line, using syntect's bundled syntaxes. A change re-highlights from its first line and stops where the old lines resume.

use crate::language::Language;
use crate::palette;
use std::sync::OnceLock;
use syntect::highlighting::{FontStyle, HighlightIterator, HighlightState, Highlighter, Theme};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

/// One run of characters in a line with one style. Offsets are characters within the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub color: [u8; 3],
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checkpoint {
    parse: ParseState,
    highlight: HighlightState,
}

/// The highlighting of one open file, kept per line so an edit only re-runs the lines it changes.
pub struct SyntaxHighlighter {
    language: Language,
    syntax: &'static SyntaxReference,
    theme: Theme,
    dark: bool,
    before: Vec<Checkpoint>,
    texts: Vec<String>,
    spans: Vec<Vec<Span>>,
}

static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();

fn syntaxes() -> &'static SyntaxSet {
    SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines)
}

impl SyntaxHighlighter {
    /// A highlighter for a language, in the dark or the light colour scheme. Plain text and unknown names highlight as plain text.
    pub fn new(language: Language, dark: bool) -> Self {
        let set = syntaxes();
        let syntax = set
            .find_syntax_by_name(language.syntax_name())
            .unwrap_or_else(|| set.find_syntax_plain_text());
        Self {
            language,
            syntax,
            theme: palette::theme(dark),
            dark,
            before: Vec::new(),
            texts: Vec::new(),
            spans: Vec::new(),
        }
    }

    /// Re-highlights the lines of a buffer from `from_line` on. Lines before it keep their spans, and lines after it keep theirs once their starting state matches again.
    pub fn update(&mut self, lines: &[String], from_line: usize) {
        let old_lines = self.texts.len();
        let from = from_line.min(old_lines).min(lines.len());
        let highlighter = Highlighter::new(&self.theme);
        let mut state = self.checkpoint(from, &highlighter);
        let mut before = self.before.get(..from).unwrap_or_default().to_vec();
        let mut texts = self.texts.get(..from).unwrap_or_default().to_vec();
        let mut spans = self.spans.get(..from).unwrap_or_default().to_vec();
        for (index, line) in lines.iter().enumerate().skip(from) {
            let reusable = index < old_lines
                && self.texts[index] == *line
                && self.before.get(index) == Some(&state);
            before.push(state.clone());
            if reusable {
                spans.push(self.spans[index].clone());
                state = self
                    .before
                    .get(index + 1)
                    .cloned()
                    .unwrap_or_else(|| state.clone());
            } else {
                let (line_spans, next) = self.run_line(line, state, &highlighter);
                spans.push(line_spans);
                state = next;
            }
            texts.push(line.clone());
        }
        before.push(state);
        self.before = before;
        self.texts = texts;
        self.spans = spans;
    }

    /// The styled spans of a line, empty when the line is unknown.
    pub fn spans(&self, line: usize) -> &[Span] {
        self.spans.get(line).map(Vec::as_slice).unwrap_or_default()
    }

    pub(crate) fn initial(&self) -> Checkpoint {
        let highlighter = Highlighter::new(&self.theme);
        Checkpoint {
            parse: ParseState::new(self.syntax),
            highlight: HighlightState::new(&highlighter, ScopeStack::new()),
        }
    }

    pub(crate) fn line(&self, line: &str, checkpoint: Checkpoint) -> (Vec<Span>, Checkpoint) {
        self.run_line(line, checkpoint, &Highlighter::new(&self.theme))
    }

    fn checkpoint(&self, line: usize, highlighter: &Highlighter) -> Checkpoint {
        match self.before.get(line) {
            Some(checkpoint) => checkpoint.clone(),
            None => Checkpoint {
                parse: ParseState::new(self.syntax),
                highlight: HighlightState::new(highlighter, ScopeStack::new()),
            },
        }
    }

    fn run_line(
        &self,
        line: &str,
        mut checkpoint: Checkpoint,
        highlighter: &Highlighter,
    ) -> (Vec<Span>, Checkpoint) {
        if self.language == Language::GraphQl {
            return (graphql_spans(line, self.dark), checkpoint);
        }
        if self.language == Language::PowerShell {
            return (powershell_spans(line), checkpoint);
        }
        let input = match self.language {
            Language::JavaScript | Language::Jsx | Language::Tsx => {
                format!("{}\n", without_tag_slashes(line))
            }
            _ => format!("{line}\n"),
        };
        let line_chars = line.chars().count();
        let Ok(ops) = checkpoint.parse.parse_line(&input, syntaxes()) else {
            return (Vec::new(), checkpoint);
        };
        let mut spans = Vec::new();
        let mut at = 0;
        for (style, piece) in
            HighlightIterator::new(&mut checkpoint.highlight, &ops, &input, highlighter)
        {
            let width = piece.chars().count();
            let end = (at + width).min(line_chars);
            if end > at {
                spans.push(Span {
                    start: at,
                    end,
                    color: [style.foreground.r, style.foreground.g, style.foreground.b],
                    bold: style.font_style.contains(FontStyle::BOLD),
                    italic: style.font_style.contains(FontStyle::ITALIC),
                    underline: style.font_style.contains(FontStyle::UNDERLINE),
                });
            }
            at += width;
        }
        if palette::is_c_like(self.language) {
            spans = palette::recolor(line, &spans, self.language, self.dark);
        }
        (spans, checkpoint)
    }
}

/// The JavaScript grammar has no JSX and reads the slash of `</name>` or `<name />` as the start of a pattern,
/// which colours everything after it. The parser gets a space there; positions stay the same.
fn without_tag_slashes(line: &str) -> String {
    let mut before = '\0';
    let mut chars = line.chars().peekable();
    let mut out = String::with_capacity(line.len());
    while let Some(ch) = chars.next() {
        let closes = before == '<';
        let ends_itself = chars.peek() == Some(&'>')
            && (before.is_alphanumeric()
                || before.is_whitespace()
                || matches!(before, '"' | '\'' | '}'));
        out.push(if ch == '/' && (closes || ends_itself) {
            ' '
        } else {
            ch
        });
        before = ch;
    }
    out
}

/// GraphQL has no grammar in syntect's set: names, keywords, strings, numbers, `$variables` and comments.
fn graphql_spans(line: &str, dark: bool) -> Vec<Span> {
    const KEYWORDS: [&str; 15] = [
        "query",
        "mutation",
        "subscription",
        "fragment",
        "on",
        "type",
        "input",
        "enum",
        "interface",
        "union",
        "scalar",
        "schema",
        "true",
        "false",
        "null",
    ];
    let shade = |night: [u8; 3], day: [u8; 3]| if dark { night } else { day };
    let chars: Vec<char> = line.chars().collect();
    let word = |ch: &char| ch.is_alphanumeric() || *ch == '_';
    let mut spans = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        let first = chars[at];
        at += 1;
        let color = if first == '#' {
            at = chars.len();
            Some(shade([106, 153, 85], [0, 128, 0]))
        } else if first == '"' {
            while at < chars.len() {
                at += 1;
                if chars[at - 1] == '\\' {
                    at = (at + 1).min(chars.len());
                } else if chars[at - 1] == '"' {
                    break;
                }
            }
            Some(shade([206, 145, 120], [163, 21, 21]))
        } else if first.is_ascii_digit() {
            while chars.get(at).is_some_and(|ch| word(ch) || *ch == '.') {
                at += 1;
            }
            Some(shade([181, 206, 168], [9, 134, 88]))
        } else if first == '$' || first == '@' || word(&first) {
            while chars.get(at).is_some_and(word) {
                at += 1;
            }
            let name: String = chars[start..at].iter().collect();
            Some(if KEYWORDS.contains(&name.as_str()) {
                shade([86, 156, 214], [0, 0, 255])
            } else if first == '$' || first == '@' {
                shade([78, 201, 176], [38, 127, 153])
            } else {
                shade([156, 220, 254], [0, 16, 128])
            })
        } else {
            None
        };
        if let Some(color) = color {
            spans.push(Span {
                start,
                end: at,
                color,
                bold: false,
                italic: false,
                underline: false,
            });
        }
    }
    spans
}

fn powershell_spans(line: &str) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        let (end, style) = powershell_token(&chars, at);
        at = end;
        spans.push(Span {
            start,
            end: at,
            color: style,
            bold: false,
            italic: false,
            underline: false,
        });
    }
    spans
}

fn powershell_token(chars: &[char], start: usize) -> (usize, [u8; 3]) {
    let mut end = start;
    let style = if chars[start] == '#' {
        (chars.len(), [106, 153, 85])
    } else if chars[start] == '\'' || chars[start] == '"' {
        let quote = chars[start];
        end += 1;
        while end < chars.len() {
            let current = chars[end];
            end += 1;
            if current == quote {
                if chars.get(end) == Some(&quote) {
                    end += 1;
                } else {
                    break;
                }
            }
        }
        (end, [206, 145, 120])
    } else if chars[start] == '$' {
        end += 1;
        while chars
            .get(end)
            .is_some_and(|ch| ch.is_alphanumeric() || *ch == '_')
        {
            end += 1;
        }
        (end, [129, 161, 193])
    } else if chars[start].is_alphabetic() || chars[start] == '-' {
        end += 1;
        while chars
            .get(end)
            .is_some_and(|ch| ch.is_alphanumeric() || *ch == '-' || *ch == '_')
        {
            end += 1;
        }
        let word: String = chars[start..end].iter().collect();
        let keyword = [
            "function", "param", "if", "else", "foreach", "return", "switch", "class", "throw",
            "try", "catch",
        ]
        .iter()
        .any(|keyword| word.eq_ignore_ascii_case(keyword));
        let color = if keyword {
            [198, 120, 221]
        } else if word.starts_with("Write-") || word.starts_with("Get-") || word.starts_with("Set-")
        {
            [130, 170, 255]
        } else {
            [204, 204, 204]
        };
        (end, color)
    } else {
        end += 1;
        while end < chars.len()
            && chars[end] != '#'
            && chars[end] != '$'
            && chars[end] != '\''
            && chars[end] != '"'
            && !chars[end].is_alphabetic()
        {
            end += 1;
        }
        (end, [204, 204, 204])
    };
    style
}
