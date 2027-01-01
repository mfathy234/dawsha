//! Recently used project folders, most recent first. Windows paths: two spellings of one folder
//! (case, `/` or `\`, trailing separators) count as the same entry. A Mac path (`/Users/me`) keeps its `/`.

/// Tidies a folder path: trims spaces and surrounding quotes, uses `\` throughout and drops
/// trailing separators, except that a drive root keeps one (`C:` and `C:\` give `C:\`). On a Mac a path
/// from the root is only trimmed: there `\` is no separator.
/// None when nothing is left.
pub fn clean(path: &str) -> Option<String> {
    let trimmed = path.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|p| p.strip_suffix('"'))
        .unwrap_or(trimmed);
    let unquoted = unquoted.trim();
    if separator(unquoted) == '/' {
        let body = unquoted.trim_end_matches('/');
        return Some(if body.is_empty() { "/" } else { body }.to_string());
    }
    let slashes = unquoted.replace('/', "\\");
    let body = slashes.trim_end_matches('\\');
    if body.is_empty() {
        return None;
    }
    if is_drive(body) {
        return Some(format!("{body}\\"));
    }
    Some(body.to_string())
}

/// What stands between the parts of a tidied path: `/` in a Mac path, else `\`.
pub fn separator(path: &str) -> char {
    if cfg!(not(windows)) && path.starts_with('/') {
        '/'
    } else {
        '\\'
    }
}

/// A bare drive such as `C:`.
fn is_drive(path: &str) -> bool {
    let mut chars = path.chars();
    matches!((chars.next(), chars.next(), chars.next()), (Some(letter), Some(':'), None) if letter.is_ascii_alphabetic())
}

/// Whether two paths name the same folder.
pub fn same(a: &str, b: &str) -> bool {
    match (clean(a), clean(b)) {
        (Some(a), Some(b)) => a.to_lowercase() == b.to_lowercase(),
        _ => false,
    }
}

/// A new list with `path` first and no other spelling of it, at most `cap` long. A path that
/// cleans to nothing leaves the list as it was (cut to `cap`).
pub fn push(list: &[String], path: &str, cap: usize) -> Vec<String> {
    let Some(first) = clean(path) else {
        return list.iter().take(cap).cloned().collect();
    };
    std::iter::once(first.clone())
        .chain(list.iter().filter(|item| !same(item, &first)).cloned())
        .take(cap)
        .collect()
}

/// A new list without any spelling of `path`.
pub fn remove(list: &[String], path: &str) -> Vec<String> {
    list.iter()
        .filter(|item| !same(item, path))
        .cloned()
        .collect()
}

/// The folder's own name (`C:\Work\dawsha` gives `dawsha`); a drive root gives the drive (`C:`).
pub fn label(path: &str) -> String {
    let Some(clean) = clean(path) else {
        return String::new();
    };
    let separator = separator(&clean);
    let body = clean.trim_end_matches(separator);
    if body.is_empty() {
        return clean;
    }
    if is_drive(body) {
        return body.to_string();
    }
    body.rsplit(separator).next().unwrap_or(body).to_string()
}
