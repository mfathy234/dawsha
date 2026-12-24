use dawsha_editor::diff::{side_by_side, LineChange};
use dawsha_editor::language::Language;
use dawsha_editor::SyntaxHighlighter;

fn lines(text: &str) -> Vec<String> {
    text.split('\n').map(str::to_string).collect()
}

#[test]
fn common_languages_get_coloured_spans() {
    let samples = [
        (Language::TypeScript, "const x: number = 1;"),
        (Language::JavaScript, "const x = 1;"),
        (Language::CSharp, "public class A { int x = 1; }"),
        (Language::Python, "def f(x):"),
        (Language::Json, "{\"a\": 1}"),
        (Language::Markdown, "# Title"),
        (Language::Css, "a { color: red; }"),
        (Language::Html, "<div class=\"x\">"),
        (Language::Sql, "SELECT * FROM t;"),
        (Language::Yaml, "key: value"),
        (Language::Rust, "fn main() {}"),
    ];
    for (language, sample) in samples {
        let mut highlighter = SyntaxHighlighter::new(language, true);
        highlighter.update(&lines(sample), 0);
        assert!(
            highlighter.spans(0).len() > 1,
            "{language:?} should split {sample:?} into styled runs"
        );
        let covered = highlighter
            .spans(0)
            .last()
            .map(|span| span.end)
            .unwrap_or(0);
        assert_eq!(
            covered,
            sample.chars().count(),
            "{language:?} spans should cover the line"
        );
    }
}

#[test]
fn side_by_side_pairs_changed_lines_and_keeps_additions_apart() {
    let rows = side_by_side("a\nb\nc", "a\nB\nc\nd");
    let kinds: Vec<LineChange> = rows.iter().map(|row| row.change).collect();
    assert_eq!(
        kinds,
        vec![
            LineChange::Same,
            LineChange::Changed,
            LineChange::Same,
            LineChange::Added
        ]
    );
    assert_eq!(rows[1].left, Some((1, "b".to_string())));
    assert_eq!(rows[1].right, Some((1, "B".to_string())));
    assert_eq!(rows[3].left, None);
    assert_eq!(rows[3].right, Some((3, "d".to_string())));
}

#[test]
fn jsx_closing_tags_do_not_colour_the_code_after_them() {
    let source = [
        "const Context = createContext<ThemeValue>({ theme: 'light' })",
        "export function Provider({ children }: { children: ReactNode }) {",
        "  return <Context.Provider value={{ toggle: () => set('dark') }}>{children}</Context.Provider>",
        "}",
        "const icon = <Icon name=\"sun\" />",
        "export function useTheme(): ThemeValue {",
    ];
    let mut highlighter = SyntaxHighlighter::new(Language::Tsx, true);
    highlighter.update(&lines(&source.join("\n")), 0);

    let colour_at = |line: usize, word: &str| {
        let at = source[line].find(word).expect("word is in the line");
        highlighter
            .spans(line)
            .iter()
            .find(|span| span.start <= at && at < span.end)
            .map(|span| span.color)
    };
    assert_eq!(colour_at(3, "}"), Some([212, 212, 212]));
    assert_eq!(colour_at(4, "const"), Some([86, 156, 214]));
    assert_eq!(colour_at(5, "export"), Some([197, 134, 192]));
    assert_eq!(colour_at(5, "useTheme"), Some([220, 220, 170]));
    assert_eq!(colour_at(5, "ThemeValue"), Some([78, 201, 176]));
}
