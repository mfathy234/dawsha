//! Maps adapter paths to repo-relative paths and back, in the checkout's own separator style (dap/paths.ts).

fn windows_style(value: &str) -> bool {
    let bytes = value.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    drive || value.starts_with("\\\\")
}

fn slash(value: &str) -> String {
    value.replace('\\', "/")
}

/// An absolute adapter path as a path relative to the checkout (forward slashes), or the path unchanged when it is outside.
pub fn to_repo_path(root: &str, absolute: &str) -> String {
    let win = windows_style(root);
    let base = slash(root).trim_end_matches('/').to_string();
    let target = slash(absolute);
    let same = |a: &str, b: &str| {
        if win {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    if target.len() > base.len()
        && target.is_char_boundary(base.len())
        && same(&target[..base.len()], &base)
        && target.as_bytes()[base.len()] == b'/'
    {
        return target[base.len() + 1..].to_string();
    }
    absolute.to_string()
}

/// True when the adapter path is inside the checkout.
pub fn is_inside(root: &str, absolute: &str) -> bool {
    to_repo_path(root, absolute) != absolute
}

/// A repo-relative path as the absolute path the adapter expects, in the checkout's separator style.
pub fn to_absolute_path(root: &str, repo: &str) -> String {
    if windows_style(repo) || repo.starts_with('/') {
        return repo.to_string();
    }
    let win = windows_style(root);
    let base = root.trim_end_matches(['\\', '/']);
    let joined = format!("{}/{}", slash(base), slash(repo));
    if win {
        joined.replace('/', "\\")
    } else {
        joined
    }
}
