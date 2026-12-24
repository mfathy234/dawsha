//! The language of a file, from its name, and the comment tokens and highlighting name each language uses.

/// The languages the Files view names. Anything else is plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    JavaScript,
    TypeScript,
    Jsx,
    Tsx,
    Json,
    Markdown,
    Css,
    Html,
    Python,
    Xml,
    Yaml,
    Sql,
    CSharp,
    GraphQl,
    Shell,
    PowerShell,
    Rust,
    Plain,
}

/// How a language comments a line or a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentToken {
    Line(&'static str),
    Block(&'static str, &'static str),
}

/// The language a file path is edited as, by its name first and then its extension.
pub fn language_for_path(path: &str) -> Language {
    let name = path.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    match name.as_str() {
        "dockerfile" | ".bashrc" | ".zshrc" => return Language::Shell,
        ".babelrc" => return Language::Json,
        _ => {}
    }
    let Some((_, extension)) = name.rsplit_once('.') else {
        return Language::Plain;
    };
    match extension {
        "js" | "mjs" | "cjs" => Language::JavaScript,
        "ts" | "mts" | "cts" => Language::TypeScript,
        "jsx" => Language::Jsx,
        "tsx" => Language::Tsx,
        "json" | "jsonc" => Language::Json,
        "md" | "markdown" => Language::Markdown,
        "css" => Language::Css,
        "html" | "htm" => Language::Html,
        "py" => Language::Python,
        "xml" | "svg" | "csproj" => Language::Xml,
        "yml" | "yaml" => Language::Yaml,
        "sql" => Language::Sql,
        "cs" => Language::CSharp,
        "sh" | "bash" | "zsh" => Language::Shell,
        "ps1" | "psm1" => Language::PowerShell,
        "rs" => Language::Rust,
        _ => Language::Plain,
    }
}

impl Language {
    /// The comment token Monaco's language configuration uses for this language, or None for plain text.
    pub fn comment_token(self) -> Option<CommentToken> {
        match self {
            Language::JavaScript
            | Language::TypeScript
            | Language::Jsx
            | Language::Tsx
            | Language::CSharp
            | Language::Rust
            | Language::Json => Some(CommentToken::Line("//")),
            Language::Python
            | Language::Yaml
            | Language::Shell
            | Language::PowerShell
            | Language::GraphQl => Some(CommentToken::Line("#")),
            Language::Sql => Some(CommentToken::Line("--")),
            Language::Css => Some(CommentToken::Block("/*", "*/")),
            Language::Html | Language::Xml | Language::Markdown => {
                Some(CommentToken::Block("<!--", "-->"))
            }
            Language::Plain => None,
        }
    }

    /// The syntax name the highlighter looks up in syntect's bundled set. That set has no TypeScript or PowerShell grammar: TypeScript uses the JavaScript one, PowerShell is plain text.
    pub fn syntax_name(self) -> &'static str {
        match self {
            Language::JavaScript | Language::Jsx | Language::TypeScript | Language::Tsx => {
                "JavaScript"
            }
            Language::Json => "JSON",
            Language::Markdown => "Markdown",
            Language::Css => "CSS",
            Language::Html => "HTML",
            Language::Python => "Python",
            Language::Xml => "XML",
            Language::Yaml => "YAML",
            Language::Sql => "SQL",
            Language::CSharp => "C#",
            Language::Shell => "Bourne Again Shell (bash)",
            Language::Rust => "Rust",
            Language::PowerShell | Language::GraphQl | Language::Plain => "Plain Text",
        }
    }
}
