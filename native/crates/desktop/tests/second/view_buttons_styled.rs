use std::fs;
use std::path::PathBuf;

/// Every Rust file under `src/view`, so a new screen is checked without being listed here.
fn view_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).expect("view folder") {
        let path = entry.expect("view entry").path();
        if path.is_dir() {
            files.extend(view_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    files.sort();
    files
}

#[test]
fn every_view_button_expression_has_a_style() {
    let view_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/view");
    let mut unstyled = Vec::new();

    for path in view_files(&view_dir) {
        let source = fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("Could not read view source {}: {error}", path.display())
        });
        for (offset, _) in source.match_indices("button(") {
            if offset > 0
                && source[..offset]
                    .chars()
                    .next_back()
                    .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
            {
                continue;
            }
            let expression = button_expression(&source[offset..]);
            if !expression.contains(".style(") && !styled_after_binding(&source, offset) {
                unstyled.push(format!("{} at byte {offset}", path.display()));
            }
        }
    }

    assert!(
        unstyled.is_empty(),
        "Buttons without an explicit style:\n{}",
        unstyled.join("\n")
    );
}

fn button_expression(source: &str) -> &str {
    let Some(open) = source.find('(') else {
        return source;
    };
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    let mut end = source.len();

    for (index, character) in source.char_indices().skip_while(|(index, _)| *index < open) {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == delimiter {
                quote = None;
            }
            continue;
        }
        if character == '"' || character == '\'' {
            quote = Some(character);
            continue;
        }
        match character {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = index + character.len_utf8();
                    break;
                }
            }
            _ => {}
        }
    }

    let mut chain_end = end;
    let mut nested = 0usize;
    let mut quote = None;
    let mut escaped = false;
    for (relative, character) in source[end..].char_indices() {
        if let Some(delimiter) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == delimiter {
                quote = None;
            }
            continue;
        }
        if character == '"' || character == '\'' {
            quote = Some(character);
            continue;
        }
        match character {
            '(' | '[' | '{' => nested += 1,
            ')' | ']' | '}' if nested > 0 => nested -= 1,
            ')' | ']' | '}' | ',' | ';' if nested == 0 => {
                chain_end = end + relative;
                break;
            }
            _ => {}
        }
    }
    &source[..chain_end]
}

/// True when the button is bound with `let name = button(...)` and `name` is styled later,
/// for example in each branch of an `if` that picks the primary or the ordinary style.
fn styled_after_binding(source: &str, offset: usize) -> bool {
    let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    let before = source[line_start..offset].trim();
    let Some(name) = before
        .strip_prefix("let ")
        .and_then(|rest| rest.strip_suffix('='))
        .map(|rest| rest.trim().trim_start_matches("mut ").trim())
    else {
        return false;
    };
    let rest = &source[offset..];
    let scope = &rest[..rest.len().min(1500)];
    scope.match_indices(name).any(|(index, _)| {
        scope[index + name.len()..]
            .trim_start()
            .starts_with(".style(")
    })
}
