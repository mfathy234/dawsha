//! The outline read from a file's own text, shown at once and until a language server answers.
//!
//! It lists types and functions, a class's members one level down, and Markdown headings. It is a best
//! effort: odd formatting can hide a member, but nothing inside a function body is listed.

use crate::files_ui::OutlineSymbol;
use regex::Regex;
use std::sync::LazyLock;

const MAX_ITEMS: usize = 200;
/// Longer files are only outlined up to here, so reading one never holds the window up.
const MAX_LINES: usize = 20_000;

/// The symbols of `text`, read by the rules of the language `path` names. Unknown languages give none.
pub fn local_outline(path: &str, text: &str) -> Vec<OutlineSymbol> {
    let extension = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => braces(text, Family::Script),
        "cs" | "csx" => braces(text, Family::CSharp),
        "py" => python(text),
        "md" | "markdown" | "mdx" => markdown(text),
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Family {
    Script,
    CSharp,
}

struct Rules {
    types: Option<Regex>,
    function: Option<Regex>,
    arrow: Option<Regex>,
    member: Option<Regex>,
}

fn regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

static SCRIPT: LazyLock<Rules> = LazyLock::new(|| {
    let head = r"^\s*(?:export\s+)?(?:default\s+)?(?:declare\s+)?";
    Rules {
        types: regex(&format!(
            r"{head}(?:abstract\s+)?(class|interface|type|enum)\s+([A-Za-z_$][\w$]*)"
        )),
        function: regex(&format!(
            r"{head}(?:async\s+)?function\b\s*\*?\s*([A-Za-z_$][\w$]*)"
        )),
        arrow: regex(&format!(
            r"{head}(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=\s*(?:async\s+)?(?:function\b|\([^)]*\)\s*(?::[^=]+)?=>|\($|[A-Za-z_$][\w$]*\s*=>)"
        )),
        member: regex(
            r"^\s*(?:(?:public|private|protected|static|readonly|abstract|override|async|get|set)\s+)*\*?\s*(#?[A-Za-z_$][\w$]*)\s*(?:<[^>(]*>)?\(",
        ),
    }
});

const CS_MODIFIERS: &str = r"(?:(?:public|internal|private|protected|static|sealed|abstract|partial|unsafe|readonly|file|new|virtual|override|async|extern|required)\s+)*";

static CSHARP: LazyLock<Rules> = LazyLock::new(|| {
    let head = format!(r"^\s*(?:\[[^\]]*\]\s*)*{CS_MODIFIERS}");
    Rules {
        types: regex(&format!(
            r"{head}(class|struct|interface|enum|record)(?:\s+(?:class|struct))?\s+([A-Za-z_]\w*)"
        )),
        function: regex(&format!(
            r"{head}(?:[\w<>\[\],.?]+\s+)+([A-Za-z_]\w*)\s*(?:<[^>(]*>)?\s*\("
        )),
        arrow: regex(&format!(
            r"{head}[\w<>\[\],.?]+\s+([A-Za-z_]\w*)\s*(?:\{{\s*(?:get|set|init)\b|=>)"
        )),
        member: None,
    }
});

const STATEMENTS: &[&str] = &[
    "if", "else", "for", "foreach", "while", "do", "switch", "using", "lock", "return", "throw",
    "await", "yield", "var", "catch", "try", "goto", "case", "break", "continue", "with",
    "function",
];

fn first_word(line: &str) -> &str {
    line.trim_start()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default()
}

/// The line with strings and comments taken out, so that braces can be counted. `comment` and
/// `template` carry an open block comment or template literal to the next line.
fn bare(line: &str, comment: &mut bool, template: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if *comment {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                *comment = false;
            }
        } else if *template {
            match c {
                '\\' => {
                    chars.next();
                }
                '`' => *template = false,
                _ => {}
            }
        } else if let Some(open) = quote {
            match c {
                '\\' => {
                    chars.next();
                }
                _ if c == open => quote = None,
                _ => {}
            }
        } else {
            match c {
                '/' if chars.peek() == Some(&'/') => break,
                '/' if chars.peek() == Some(&'*') => {
                    chars.next();
                    *comment = true;
                }
                '"' | '\'' => quote = Some(c),
                '`' => *template = true,
                _ => out.push(c),
            }
        }
    }
    out
}

fn symbol(name: &str, kind: &str, line: usize, depth: usize) -> OutlineSymbol {
    OutlineSymbol {
        name: name.to_string(),
        kind: kind.to_string(),
        line: line + 1,
        depth,
    }
}

fn braces(text: &str, family: Family) -> Vec<OutlineSymbol> {
    let rules: &Rules = match family {
        Family::Script => &SCRIPT,
        Family::CSharp => &CSHARP,
    };
    let mut out = Vec::new();
    // Each open type: the brace depth it was declared at, and whether its body has begun.
    let mut open: Vec<(i64, bool)> = Vec::new();
    let mut depth = 0_i64;
    let (mut comment, mut template) = (false, false);
    for (index, line) in text.lines().take(MAX_LINES).enumerate() {
        if out.len() >= MAX_ITEMS {
            break;
        }
        let code = bare(line, &mut comment, &mut template);
        let member_level = open.last().is_some_and(|(at, _)| depth == at + 1);
        // A namespace's braces hold C# types without being a type themselves.
        let type_level =
            member_level || (open.is_empty() && (family == Family::CSharp || depth == 0));
        let statement = STATEMENTS.contains(&first_word(&code));
        if let Some(found) = rules
            .types
            .as_ref()
            .filter(|_| type_level && !statement)
            .and_then(|types| types.captures(&code))
        {
            let kind = match &found[1] {
                "class" | "struct" | "record" => "class",
                _ => "interface",
            };
            out.push(symbol(&found[2], kind, index, open.len()));
            open.push((depth, false));
        } else if member_level && !statement {
            let method = match family {
                Family::Script => rules.member.as_ref(),
                Family::CSharp => rules.function.as_ref(),
            };
            let property = rules.arrow.as_ref().filter(|_| family == Family::CSharp);
            if let Some(found) = method.and_then(|method| method.captures(&code)) {
                out.push(symbol(&found[1], "method", index, open.len()));
            } else if let Some(found) = property.and_then(|property| property.captures(&code)) {
                out.push(symbol(&found[1], "constant", index, open.len()));
            }
        } else if family == Family::Script && depth == 0 && open.is_empty() {
            let found = [&rules.function, &rules.arrow]
                .into_iter()
                .flatten()
                .find_map(|rule| rule.captures(&code));
            if let Some(found) = found {
                out.push(symbol(&found[1], "function", index, 0));
            }
        }
        for c in code.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
        if let Some(top) = open.last_mut() {
            if depth > top.0 || code.contains('{') {
                top.1 = true;
            }
        }
        while open
            .last()
            .is_some_and(|(at, entered)| *entered && depth <= *at)
        {
            open.pop();
        }
    }
    out
}

fn python(text: &str) -> Vec<OutlineSymbol> {
    let mut out = Vec::new();
    let mut class_open = false;
    let mut member_indent = None;
    for (index, line) in text.lines().take(MAX_LINES).enumerate() {
        let code = line.trim_start();
        if code.is_empty() || code.starts_with('#') || out.len() >= MAX_ITEMS {
            continue;
        }
        let indent = line.len() - code.len();
        let code = code.strip_prefix("async ").unwrap_or(code);
        let found = code
            .strip_prefix("class ")
            .map(|rest| ("class", rest))
            .or_else(|| code.strip_prefix("def ").map(|rest| ("function", rest)));
        if indent == 0 {
            class_open = found.is_some_and(|(kind, _)| kind == "class");
            member_indent = None;
        } else if class_open && member_indent.is_none() {
            member_indent = Some(indent);
        }
        let Some((kind, rest)) = found else {
            continue;
        };
        let name = rest
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or_default();
        if indent == 0 {
            out.push(symbol(name, kind, index, 0));
        } else if class_open && member_indent == Some(indent) {
            out.push(symbol(name, kind, index, 1));
        }
    }
    out
}

fn markdown(text: &str) -> Vec<OutlineSymbol> {
    let mut out = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().take(MAX_LINES).enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if fenced || level == 0 || level > 6 || out.len() >= MAX_ITEMS {
            continue;
        }
        let rest = line.trim_start_matches('#');
        let name = rest.trim().trim_end_matches('#').trim();
        if rest.starts_with(' ') && !name.is_empty() {
            out.push(symbol(name, "heading", index, level - 1));
        }
    }
    out
}
