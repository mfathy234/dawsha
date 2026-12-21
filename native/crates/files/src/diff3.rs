//! The three-way merge behind the Files conflict view: base is the last saved text, mine the buffer, theirs the disk.

use crate::line_diff::{detect_eol, diff_hunks, split_lines, LineHunk};

/// One part of a merge: text both sides agree on, or a conflict with each side's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeChunk {
    Ok {
        lines: Vec<String>,
    },
    Conflict {
        base: Vec<String>,
        mine: Vec<String>,
        theirs: Vec<String>,
    },
}

/// The choice made for one conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Mine,
    Theirs,
    Both,
    Base,
}

/// A merge: its chunks in order and the line ending the result is written with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeResult {
    pub chunks: Vec<MergeChunk>,
    pub eol: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Mine,
    Theirs,
}

fn apply_hunks(base: &[String], from: usize, to: usize, hunks: &[&LineHunk]) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = from;
    for hunk in hunks {
        out.extend_from_slice(&base[at..hunk.start]);
        out.extend(hunk.lines.iter().cloned());
        at = hunk.end;
    }
    out.extend_from_slice(&base[at..to]);
    out
}

fn push_ok(chunks: &mut Vec<MergeChunk>, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    if let Some(MergeChunk::Ok { lines: last }) = chunks.last_mut() {
        last.extend_from_slice(lines);
    } else {
        chunks.push(MergeChunk::Ok {
            lines: lines.to_vec(),
        });
    }
}

/// Three-way merge of line lists. A change only one side made applies; the same change on both sides applies once;
/// overlapping different changes are conflicts.
pub fn diff3_lines(base: &[String], mine: &[String], theirs: &[String]) -> Vec<MergeChunk> {
    let mut tagged: Vec<(LineHunk, Side)> = diff_hunks(base, mine)
        .into_iter()
        .map(|hunk| (hunk, Side::Mine))
        .collect();
    tagged.extend(
        diff_hunks(base, theirs)
            .into_iter()
            .map(|hunk| (hunk, Side::Theirs)),
    );
    tagged.sort_by(|x, y| x.0.start.cmp(&y.0.start).then(x.0.end.cmp(&y.0.end)));
    let mut chunks = Vec::new();
    let mut at = 0;
    let mut index = 0;
    while index < tagged.len() {
        let start = tagged[index].0.start;
        let mut end = tagged[index].0.end;
        let mut group = vec![index];
        index += 1;
        while index < tagged.len() && tagged[index].0.start <= end {
            end = end.max(tagged[index].0.end);
            group.push(index);
            index += 1;
        }
        push_ok(&mut chunks, &base[at..start]);
        at = end;
        let mine_hunks: Vec<&LineHunk> = group
            .iter()
            .filter(|&&g| tagged[g].1 == Side::Mine)
            .map(|&g| &tagged[g].0)
            .collect();
        let theirs_hunks: Vec<&LineHunk> = group
            .iter()
            .filter(|&&g| tagged[g].1 == Side::Theirs)
            .map(|&g| &tagged[g].0)
            .collect();
        let mine_lines = apply_hunks(base, start, end, &mine_hunks);
        let theirs_lines = apply_hunks(base, start, end, &theirs_hunks);
        if theirs_hunks.is_empty() {
            push_ok(&mut chunks, &mine_lines);
        } else if mine_hunks.is_empty() || mine_lines == theirs_lines {
            push_ok(&mut chunks, &theirs_lines);
        } else {
            chunks.push(MergeChunk::Conflict {
                base: base[start..end].to_vec(),
                mine: mine_lines,
                theirs: theirs_lines,
            });
        }
    }
    push_ok(&mut chunks, &base[at..]);
    chunks
}

/// The merge of three texts, with the line ending taken from them.
pub fn diff3_merge(base: &str, mine: &str, theirs: &str) -> MergeResult {
    MergeResult {
        chunks: diff3_lines(&split_lines(base), &split_lines(mine), &split_lines(theirs)),
        eol: detect_eol(&[mine, theirs, base]),
    }
}

/// How many conflicts a merge has.
pub fn conflict_count(chunks: &[MergeChunk]) -> usize {
    chunks
        .iter()
        .filter(|chunk| matches!(chunk, MergeChunk::Conflict { .. }))
        .count()
}

/// The lines a conflict becomes under one choice.
pub fn resolution_lines(
    base: &[String],
    mine: &[String],
    theirs: &[String],
    choice: Resolution,
) -> Vec<String> {
    match choice {
        Resolution::Mine => mine.to_vec(),
        Resolution::Theirs => theirs.to_vec(),
        Resolution::Both => mine.iter().chain(theirs.iter()).cloned().collect(),
        Resolution::Base => base.to_vec(),
    }
}

/// The merged text. `resolutions` is by conflict index; a conflict without a choice is written with git-style markers,
/// so it can never pass for clean text.
pub fn merged_text(result: &MergeResult, resolutions: &[Option<Resolution>]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut conflict = 0;
    for chunk in &result.chunks {
        match chunk {
            MergeChunk::Ok { lines: kept } => lines.extend(kept.iter().cloned()),
            MergeChunk::Conflict { base, mine, theirs } => {
                let choice = resolutions.get(conflict).copied().flatten();
                conflict += 1;
                match choice {
                    Some(choice) => lines.extend(resolution_lines(base, mine, theirs, choice)),
                    None => {
                        lines.push("<<<<<<< mine".to_string());
                        lines.extend(mine.iter().cloned());
                        lines.push("=======".to_string());
                        lines.extend(theirs.iter().cloned());
                        lines.push(">>>>>>> theirs".to_string());
                    }
                }
            }
        }
    }
    lines.join(result.eol)
}

/// Whether every conflict of a merge has a choice.
pub fn all_resolved(result: &MergeResult, resolutions: &[Option<Resolution>]) -> bool {
    let total = conflict_count(&result.chunks);
    (0..total).all(|index| resolutions.get(index).copied().flatten().is_some())
}
