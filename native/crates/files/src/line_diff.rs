//! Line diffing for the three-way merge: a longest-common-subsequence match of two line lists, as the range edits that turn one into the other.

/// The most table cells one diff builds; a bigger middle becomes one replacement.
const MAX_CELLS: usize = 4_000_000;

/// A change that replaces `base[start..end]` with `lines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHunk {
    pub start: usize,
    pub end: usize,
    pub lines: Vec<String>,
}

/// Splits text into lines on `\n`, dropping the `\r` of a `\r\n` pair; the last piece is kept as it is.
pub fn split_lines(text: &str) -> Vec<String> {
    let pieces: Vec<&str> = text.split('\n').collect();
    let last = pieces.len().saturating_sub(1);
    pieces
        .iter()
        .enumerate()
        .map(|(index, piece)| {
            if index < last {
                piece.strip_suffix('\r').unwrap_or(piece)
            } else {
                piece
            }
            .to_string()
        })
        .collect()
}

/// The line ending of the first text that has a line break: CRLF when that line ends with `\r`, LF otherwise.
pub fn detect_eol(texts: &[&str]) -> &'static str {
    for text in texts {
        if let Some(at) = text.find('\n') {
            if at > 0 {
                return if text.as_bytes()[at - 1] == b'\r' {
                    "\r\n"
                } else {
                    "\n"
                };
            }
        }
    }
    "\n"
}

fn common_head(a: &[String], b: &[String]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

fn common_tail(a: &[String], b: &[String], head: usize) -> usize {
    let limit = a
        .len()
        .saturating_sub(head)
        .min(b.len().saturating_sub(head));
    (0..limit)
        .take_while(|&tail| a[a.len() - 1 - tail] == b[b.len() - 1 - tail])
        .count()
}

/// The lines two lists share, as index pairs in order. Common ends are peeled first; a huge middle shares nothing.
fn match_pairs(a: &[String], b: &[String]) -> Vec<(usize, usize)> {
    let head = common_head(a, b);
    let tail = common_tail(a, b, head);
    let mut pairs: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    let n = a.len() - head - tail;
    let m = b.len() - head - tail;
    if n > 0 && m > 0 && n.saturating_mul(m) <= MAX_CELLS {
        pairs.extend(
            middle_pairs(&a[head..head + n], &b[head..head + m])
                .into_iter()
                .map(|(i, j)| (head + i, head + j)),
        );
    }
    pairs.extend((0..tail).map(|k| (a.len() - tail + k, b.len() - tail + k)));
    pairs
}

fn middle_pairs(a: &[String], b: &[String]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let width = m + 1;
    let mut table = vec![0usize; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * width + j] = if a[i] == b[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// The edits that turn `base` into `other`, as replacements of base ranges.
pub fn diff_hunks(base: &[String], other: &[String]) -> Vec<LineHunk> {
    let mut hunks = Vec::new();
    let (mut i, mut j) = (0, 0);
    let sentinel = (base.len(), other.len());
    for (x, y) in match_pairs(base, other)
        .into_iter()
        .chain(std::iter::once(sentinel))
    {
        if i < x || j < y {
            hunks.push(LineHunk {
                start: i,
                end: x,
                lines: other[j..y].to_vec(),
            });
        }
        i = x + 1;
        j = y + 1;
    }
    hunks
}
