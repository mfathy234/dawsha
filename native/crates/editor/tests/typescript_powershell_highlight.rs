use dawsha_editor::{language_for_path, SyntaxHighlighter};

fn highlighted(path: &str, source: &str) -> usize {
    let mut highlighter = SyntaxHighlighter::new(language_for_path(path), true);
    highlighter.update(&[source.to_owned()], 0);
    highlighter.spans(0).len()
}

#[test]
fn typescript_and_javascript_have_syntax_spans() {
    assert!(highlighted("src/app.ts", "const value: number = 3;") > 1);
    assert!(highlighted("src/app.js", "const value = 3;") > 1);
}

#[test]
fn powershell_has_syntax_spans() {
    assert!(highlighted("scripts/run.ps1", "Write-Output 'مرحبا'") > 1);
}
