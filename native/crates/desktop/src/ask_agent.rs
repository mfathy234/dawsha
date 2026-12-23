//! The words of each "Ask agent" question.

use crate::ask_mask::{mask_code, mask_secrets};
use dawsha_profiler::{gcdump::HeapDiff, speedscope::FlameData};

/// The number of selected code characters to include.
pub const MAX_SELECTION: usize = 1200;
/// The number of code references to include.
pub const MAX_REFERENCES: usize = 8;
/// The number of profiler rows to include.
pub const MAX_PROFILER_ROWS: usize = 12;

/// Builds the database error prompt with the query and the error text.
pub fn format_query_error_message(query: &str, error: &str) -> String {
    let (query, error) = (mask_secrets(query), mask_secrets(error));
    format!(
        "Help me understand this database query error.\n\nError: {error}\n\nQuery:\n```sql\n{query}\n```\n"
    )
}

/// A CPU hotspot from a profiler trace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuHotspot<'a> {
    /// Method or frame name.
    pub name: &'a str,
    /// Percent of self time.
    pub self_percent: f64,
    /// Percent of inclusive time.
    pub total_percent: f64,
    /// Optional source location.
    pub source: Option<&'a str>,
}

/// A type that grew between heap snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeapGrowth<'a> {
    /// Type name.
    pub kind: &'a str,
    /// Byte change.
    pub size_delta: i64,
    /// Object count change.
    pub count_delta: i64,
}

/// Builds the Files code-selection prompt, including references when available.
pub fn ask_code_message(
    path: &str,
    start_line: usize,
    end_line: usize,
    symbol: Option<&str>,
    selection: &str,
    references: &[(&str, usize, &str)],
    references_by_name: bool,
) -> String {
    let range = if end_line > start_line {
        format!("#L{start_line}-{end_line}")
    } else {
        format!("#L{start_line}")
    };
    let symbol = symbol.map_or_else(String::new, |name| format!(" ({name})"));
    let mut lines = vec![format!("About @{path}{range}{symbol}:")];
    let selection = mask_code(path, selection);
    let code = if selection.trim().is_empty() {
        String::new()
    } else if selection.encode_utf16().count() > MAX_SELECTION {
        format!("{}\n…", take_utf16(&selection, MAX_SELECTION))
    } else {
        selection
    };
    if !code.is_empty() {
        lines.extend([
            String::new(),
            "```".into(),
            code.trim_end().into(),
            "```".into(),
        ]);
    }
    let shown = references.len().min(MAX_REFERENCES);
    if shown > 0 {
        lines.extend([
            String::new(),
            if references_by_name {
                "Used here, best guesses found by name:".into()
            } else {
                "Used here:".into()
            },
        ]);
        for (reference_path, line, preview) in references.iter().take(shown) {
            let preview = mask_code(reference_path, preview);
            lines.push(format!("- {reference_path}:{line}  {}", one_line(&preview)));
        }
        if references.len() > shown {
            lines.push(format!("- and {} more", references.len() - shown));
        }
    }
    lines.extend([String::new(), String::new()]);
    lines.join("\n")
}

/// Formats the profiler's CPU trace summary using Electron's row cap and wording.
pub fn format_cpu_profile(target: &str, hotspots: &[CpuHotspot<'_>]) -> String {
    let mut out = vec![
        format!(
            "Help me speed up {target}. These are the top CPU hot spots from a profiler trace:"
        ),
        String::new(),
    ];
    for (index, spot) in hotspots.iter().take(MAX_PROFILER_ROWS).enumerate() {
        out.push(format!(
            "{}. {}: self {:.1}%, total {:.1}%{}",
            index + 1,
            clip(spot.name, 200),
            spot.self_percent,
            spot.total_percent,
            spot.source
                .map_or_else(String::new, |source| format!(" ({source})"))
        ));
    }
    out.extend([
        String::new(),
        "Find these methods in the project, explain why they are slow, and suggest the changes with the biggest effect.".into(),
    ]);
    format!("{}\n", out.join("\n"))
}

/// Formats a heap comparison using Electron's row cap and wording.
pub fn format_heap_profile(
    target: &str,
    total_delta: Option<i64>,
    growth: &[HeapGrowth<'_>],
) -> String {
    let total = total_delta.map_or_else(String::new, |bytes| {
        format!(
            " The heap changed by {} overall.",
            format_bytes_delta(bytes)
        )
    });
    let mut out = vec![format!(
        "Help me find a memory leak in {target}. Two heap snapshots were compared.{total} The types that grew most:",
    ), String::new()];
    for (index, row) in growth.iter().take(MAX_PROFILER_ROWS).enumerate() {
        out.push(format!(
            "{}. {}: {}, {} objects",
            index + 1,
            clip(row.kind, 200),
            format_bytes_delta(row.size_delta),
            signed_number(row.count_delta)
        ));
    }
    out.extend([
        String::new(),
        "Find where these objects are created and kept alive in this project, and suggest a fix."
            .into(),
    ]);
    format!("{}\n", out.join("\n"))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(text: &str, max: usize) -> String {
    let count = text.encode_utf16().count();
    if count <= max {
        text.to_string()
    } else {
        format!("{}…", take_utf16(text, max.saturating_sub(1)))
    }
}

/// The question about the trace's CPU hot spots, when there are any.
pub fn cpu_prompt(target: &str, flame: Option<&FlameData>) -> Option<String> {
    let flame = flame.filter(|flame| !flame.hot.is_empty())?;
    let total = if flame.total_ms == 0.0 {
        1.0
    } else {
        flame.total_ms
    };
    let mut ordered = flame.hot.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| right.self_ms.total_cmp(&left.self_ms));
    let hotspots: Vec<CpuHotspot<'_>> = ordered
        .into_iter()
        .take(MAX_PROFILER_ROWS)
        .map(|spot| CpuHotspot {
            name: &spot.name,
            self_percent: spot.self_ms / total * 100.0,
            total_percent: spot.total_ms / total * 100.0,
            source: None,
        })
        .collect();
    Some(format_cpu_profile(target, &hotspots))
}

/// The question about the types that grew between two heaps, when any did.
pub fn heap_prompt(target: &str, diff: Option<&HeapDiff>) -> Option<String> {
    let diff = diff?;
    let mut rows: Vec<_> = diff
        .rows
        .iter()
        .filter(|row| row.bytes_delta > 0 || row.count_delta > 0)
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.bytes_delta));
    let growth: Vec<HeapGrowth<'_>> = rows
        .into_iter()
        .take(MAX_PROFILER_ROWS)
        .map(|row| HeapGrowth {
            kind: &row.name,
            size_delta: row.bytes_delta,
            count_delta: row.count_delta,
        })
        .collect();
    (!growth.is_empty()).then(|| format_heap_profile(target, Some(diff.bytes_delta), &growth))
}

fn take_utf16(text: &str, max: usize) -> String {
    let mut output = String::new();
    let mut used = 0;
    for character in text.chars() {
        let width = character.len_utf16();
        if used + width > max {
            break;
        }
        used += width;
        output.push(character);
    }
    output
}

fn format_bytes_delta(bytes: i64) -> String {
    let abs = bytes.unsigned_abs();
    let text = if abs >= 1_048_576 {
        format!(
            "{}.{:01} MB",
            abs / 1_048_576,
            abs % 1_048_576 * 10 / 1_048_576
        )
    } else if abs >= 1024 {
        format!("{}.{:01} KB", abs / 1024, abs % 1024 * 10 / 1024)
    } else {
        format!("{abs} B")
    };
    format!(
        "{}{}",
        if bytes > 0 {
            "+"
        } else if bytes < 0 {
            "-"
        } else {
            ""
        },
        text
    )
}

fn signed_number(value: i64) -> String {
    format!(
        "{}{}",
        if value > 0 {
            "+"
        } else if value < 0 {
            "-"
        } else {
            ""
        },
        value.unsigned_abs()
    )
}
