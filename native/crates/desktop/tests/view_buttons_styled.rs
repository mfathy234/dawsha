use std::fs;
use std::path::PathBuf;

const VIEW_FILES: &[&str] = &[
    "files_debug.rs",
    "files_debug_run.rs",
    "files_profiler.rs",
    "files_scm.rs",
    "files_view.rs",
    "files_nav.rs",
    "files_testing.rs",
    "files_explorer.rs",
    "files_viewer.rs",
    "tools/tools_crypto.rs",
];

#[test]
fn every_view_button_expression_has_a_style() {
    let view_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/view");
    let mut unstyled = Vec::new();

    for relative in VIEW_FILES {
        let path = view_dir.join(relative);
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
            if !expression.contains(".style(") {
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
