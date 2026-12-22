//! The editor's dark and light colours (the released app's) and the token colouring of the C-like languages,
//! whose bundled grammars do not tell types, functions and control words apart.

use crate::highlight::Span;
use crate::language::Language;
use std::str::FromStr;
use syntect::highlighting::{Color, ScopeSelectors, StyleModifier, Theme, ThemeItem};

/// The colours of the editor's surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorColors {
    pub background: [u8; 3],
    pub foreground: [u8; 3],
    pub gutter: [u8; 3],
    pub gutter_active: [u8; 3],
    pub caret: [u8; 3],
    pub selection: [u8; 3],
}

/// The editor surface colours for the dark or the light scheme.
pub const fn editor_colors(dark: bool) -> EditorColors {
    if dark {
        EditorColors {
            background: hex(0x1e1e1e),
            foreground: hex(0xd4d4d4),
            gutter: hex(0x858585),
            gutter_active: hex(0xc6c6c6),
            caret: hex(0xaeafad),
            selection: hex(0x264f78),
        }
    } else {
        EditorColors {
            background: hex(0xffffff),
            foreground: hex(0x000000),
            gutter: hex(0x237893),
            gutter_active: hex(0x0b216f),
            caret: hex(0x000000),
            selection: hex(0xadd6ff),
        }
    }
}

const fn hex(value: u32) -> [u8; 3] {
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b]
}

/// The colour of each kind of token.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TokenColors {
    keyword: [u8; 3],
    control: [u8; 3],
    function: [u8; 3],
    kind: [u8; 3],
    string: [u8; 3],
    variable: [u8; 3],
    comment: [u8; 3],
    number: [u8; 3],
    tag: [u8; 3],
    attribute: [u8; 3],
    punctuation: [u8; 3],
    constant: [u8; 3],
    regexp: [u8; 3],
    escape: [u8; 3],
    link: [u8; 3],
    invalid: [u8; 3],
}

pub(crate) const fn token_colors(dark: bool) -> TokenColors {
    if dark {
        TokenColors {
            keyword: hex(0x569cd6),
            control: hex(0xc586c0),
            function: hex(0xdcdcaa),
            kind: hex(0x4ec9b0),
            string: hex(0xce9178),
            variable: hex(0x9cdcfe),
            comment: hex(0x6a9955),
            number: hex(0xb5cea8),
            tag: hex(0x569cd6),
            attribute: hex(0x9cdcfe),
            punctuation: hex(0xd4d4d4),
            constant: hex(0x4fc1ff),
            regexp: hex(0xd16969),
            escape: hex(0xd7ba7d),
            link: hex(0x3794ff),
            invalid: hex(0xf44747),
        }
    } else {
        TokenColors {
            keyword: hex(0x0000ff),
            control: hex(0xaf00db),
            function: hex(0x795e26),
            kind: hex(0x267f99),
            string: hex(0xa31515),
            variable: hex(0x001080),
            comment: hex(0x008000),
            number: hex(0x098658),
            tag: hex(0x800000),
            attribute: hex(0xe50000),
            punctuation: hex(0x000000),
            constant: hex(0x0070c1),
            regexp: hex(0x811f3f),
            escape: hex(0xee0000),
            link: hex(0x006ab1),
            invalid: hex(0xcd3131),
        }
    }
}

fn color([r, g, b]: [u8; 3]) -> Color {
    Color { r, g, b, a: 255 }
}

/// The syntect theme that paints scopes with the editor's token colours.
pub(crate) fn theme(dark: bool) -> Theme {
    let c = token_colors(dark);
    let colors = editor_colors(dark);
    let rules: [(&str, [u8; 3]); 22] = [
        ("comment, punctuation.definition.comment", c.comment),
        ("string, punctuation.definition.string", c.string),
        ("string.regexp", c.regexp),
        ("constant", c.constant),
        ("constant.numeric", c.number),
        ("constant.language", c.keyword),
        ("constant.character.escape", c.escape),
        ("punctuation, keyword.operator", c.punctuation),
        ("keyword, storage", c.keyword),
        ("keyword.control", c.control),
        ("variable", c.variable),
        ("entity.name.function, support.function", c.function),
        (
            "entity.name.type, entity.name.class, support.type, support.class, \
             entity.other.inherited-class",
            c.kind,
        ),
        ("entity.name.tag", c.tag),
        ("entity.other.attribute-name", c.attribute),
        ("support.type.property-name", c.variable),
        (
            "meta.mapping.key string, meta.structure.dictionary.key.json string",
            c.variable,
        ),
        ("markup.heading, entity.name.section", c.keyword),
        ("markup.raw", c.string),
        ("markup.list", c.keyword),
        ("markup.underline.link", c.link),
        ("invalid", c.invalid),
    ];
    let mut theme = Theme::default();
    theme.settings.foreground = Some(color(colors.foreground));
    theme.settings.background = Some(color(colors.background));
    theme.scopes = rules
        .iter()
        .filter_map(|(selector, rgb)| {
            Some(ThemeItem {
                scope: ScopeSelectors::from_str(selector).ok()?,
                style: StyleModifier {
                    foreground: Some(color(*rgb)),
                    background: None,
                    font_style: None,
                },
            })
        })
        .collect();
    theme
}

const CONTROL: [&str; 20] = [
    "if", "else", "for", "foreach", "while", "do", "switch", "case", "break", "continue", "return",
    "throw", "try", "catch", "finally", "await", "yield", "import", "export", "from",
];

const KEYWORDS: [&str; 40] = [
    "abstract",
    "as",
    "async",
    "class",
    "const",
    "constructor",
    "declare",
    "default",
    "delete",
    "enum",
    "extends",
    "false",
    "function",
    "implements",
    "in",
    "instanceof",
    "interface",
    "is",
    "keyof",
    "let",
    "namespace",
    "new",
    "null",
    "of",
    "override",
    "private",
    "protected",
    "public",
    "readonly",
    "sealed",
    "static",
    "super",
    "this",
    "true",
    "type",
    "typeof",
    "undefined",
    "using",
    "var",
    "virtual",
];

const PRIMITIVES: [&str; 8] = [
    "number", "string", "boolean", "void", "any", "never", "unknown", "object",
];

const CSHARP_KEYWORDS: [&str; 16] = [
    "bool", "byte", "char", "decimal", "double", "float", "int", "long", "object", "record",
    "short", "string", "struct", "uint", "void", "partial",
];

/// Whether `language` is coloured token by token here.
pub(crate) fn is_c_like(language: Language) -> bool {
    matches!(
        language,
        Language::JavaScript
            | Language::TypeScript
            | Language::Jsx
            | Language::Tsx
            | Language::CSharp
    )
}

fn word_color(word: &str, next: Option<char>, csharp: bool, c: &TokenColors) -> [u8; 3] {
    if CONTROL.contains(&word) {
        c.control
    } else if KEYWORDS.contains(&word) || (csharp && CSHARP_KEYWORDS.contains(&word)) {
        c.keyword
    } else if !csharp && PRIMITIVES.contains(&word) {
        c.kind
    } else if next == Some('(') {
        c.function
    } else if word.chars().next().is_some_and(char::is_uppercase) {
        c.kind
    } else {
        c.variable
    }
}

/// Colours the words, numbers and punctuation of a line again, leaving comments, strings and patterns as they are.
pub(crate) fn recolor(line: &str, spans: &[Span], language: Language, dark: bool) -> Vec<Span> {
    let c = token_colors(dark);
    let chars: Vec<char> = line.chars().collect();
    let mut colors = vec![None; chars.len()];
    for span in spans {
        if [c.comment, c.string, c.regexp, c.escape].contains(&span.color) {
            for slot in colors.iter_mut().take(span.end).skip(span.start) {
                *slot = Some(span.color);
            }
        }
    }
    let csharp = language == Language::CSharp;
    let word_part = |ch: char| ch.is_alphanumeric() || ch == '_' || ch == '$';
    let mut at = 0;
    while at < chars.len() {
        if colors[at].is_some() {
            at += 1;
            continue;
        }
        let start = at;
        let first = chars[at];
        at += 1;
        let color = if word_part(first) {
            while at < chars.len() && colors[at].is_none() && word_part(chars[at]) {
                at += 1;
            }
            if first.is_ascii_digit() {
                c.number
            } else {
                let word: String = chars[start..at].iter().collect();
                let next = chars[at..].iter().copied().find(|ch| !ch.is_whitespace());
                word_color(&word, next, csharp, &c)
            }
        } else {
            c.punctuation
        };
        for slot in colors.iter_mut().take(at).skip(start) {
            *slot = Some(color);
        }
    }
    let mut merged: Vec<Span> = Vec::new();
    for (index, color) in colors.into_iter().flatten().enumerate() {
        match merged.last_mut() {
            Some(last) if last.color == color => last.end = index + 1,
            _ => merged.push(Span {
                start: index,
                end: index + 1,
                color,
                bold: false,
                italic: false,
                underline: false,
            }),
        }
    }
    merged
}
