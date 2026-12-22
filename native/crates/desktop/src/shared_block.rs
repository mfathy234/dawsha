//! The shared instructions kept between `dawsha:shared` markers in CLAUDE.md and AGENTS.md. Text outside the markers is
//! never changed.

use crate::instruction_files::{to_lf, with_eol};

const START: &str = "<!-- dawsha:shared:start -->";
const END: &str = "<!-- dawsha:shared:end -->";

/// Where the block is in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    Missing,
    Found(usize, usize),
}

fn find(text: &str) -> Result<Block, String> {
    let starts: Vec<usize> = text.match_indices(START).map(|(at, _)| at).collect();
    let ends: Vec<usize> = text.match_indices(END).map(|(at, _)| at).collect();
    match (starts.as_slice(), ends.as_slice()) {
        ([], []) => Ok(Block::Missing),
        ([start], [end]) if *end >= start + START.len() => Ok(Block::Found(*start, end + END.len())),
        _ if starts.len() > 1 || ends.len() > 1 => Err(
            "The shared block markers appear more than once. Remove the duplicates first.".into(),
        ),
        _ => Err("The shared block has a start or end marker missing or out of order. Fix the markers first.".into()),
    }
}

/// The shared text a file holds, with LF line endings.
pub fn read(text: &str) -> Option<String> {
    let Ok(Block::Found(start, end)) = find(text) else {
        return None;
    };
    let inner = to_lf(&text[start + START.len()..end - END.len()]);
    let inner = inner.strip_prefix('\n').unwrap_or(&inner);
    Some(inner.strip_suffix('\n').unwrap_or(inner).to_string())
}

/// `text` with the block holding `shared`: replaced where it is, or added at the end.
pub fn apply(text: &str, shared: &str) -> Result<String, String> {
    let found = find(text)?;
    let crlf = text.matches("\r\n").count() * 2 >= text.matches('\n').count().max(1);
    let body = to_lf(shared);
    let block = with_eol(
        &format!("{START}\n{}\n{END}", body.trim_matches('\n')),
        crlf,
    );
    let eol = if crlf { "\r\n" } else { "\n" };
    Ok(match found {
        Block::Found(start, end) => format!("{}{block}{}", &text[..start], &text[end..]),
        Block::Missing if text.trim().is_empty() => format!("{block}{eol}"),
        Block::Missing => {
            let mut base = text.to_string();
            if !base.ends_with('\n') {
                base.push_str(eol);
            }
            if !(base.ends_with("\n\n") || base.ends_with("\n\r\n")) {
                base.push_str(eol);
            }
            format!("{base}{block}{eol}")
        }
    })
}
