//! `dotnet-gcdump report` output, and the difference between two heap snapshots.

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::pattern::{is_match, Pattern};

/// One row of the heap table: how many objects of a type and how many bytes they take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeapType {
    pub name: String,
    pub bytes: u64,
    pub count: u64,
}

/// The totals and the per-type table of one snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeapReport {
    pub total_bytes: u64,
    pub total_objects: u64,
    pub types: Vec<HeapType>,
}

/// One type's change between two snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeapDiffRow {
    pub name: String,
    pub count_before: i64,
    pub count_after: i64,
    pub count_delta: i64,
    pub bytes_before: i64,
    pub bytes_after: i64,
    pub bytes_delta: i64,
}

/// The change between two snapshots: total bytes, objects added, and the types that changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeapDiff {
    pub bytes_delta: i64,
    pub objects_added: i64,
    pub rows: Vec<HeapDiffRow>,
}

pub const MAX_DIFF_ROWS: usize = 500;

static BYTES_LINE: Pattern = LazyLock::new(|| Regex::new(r"(?i)^\s*([\d,]+)\s+GC Heap bytes").ok());
static OBJECTS_LINE: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)^\s*([\d,]+)\s+GC Heap objects").ok());
static TABLE_HEADER: Pattern =
    LazyLock::new(|| Regex::new(r"(?i)Object Bytes\s+Count\s+Type").ok());
static TABLE_ROW: Pattern =
    LazyLock::new(|| Regex::new(r"^\s*([\d,]+)\s+([\d,]+)\s+(\S.*?)\s*$").ok());

/// A number as the report writes it: digits with thousands separators.
fn number(text: &str) -> u64 {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().unwrap_or(0)
}

fn group_of(pattern: &Pattern, line: &str, index: usize) -> Option<String> {
    pattern
        .as_ref()?
        .captures(line)?
        .get(index)
        .map(|m| m.as_str().to_owned())
}

/// Reads the totals and the type table of a `dotnet-gcdump report`.
pub fn parse_gcdump_report(text: &str) -> HeapReport {
    let mut report = HeapReport::default();
    let mut in_table = false;
    for line in text.lines() {
        if let Some(value) = group_of(&BYTES_LINE, line, 1) {
            report.total_bytes = number(&value);
            continue;
        }
        if let Some(value) = group_of(&OBJECTS_LINE, line, 1) {
            report.total_objects = number(&value);
            continue;
        }
        if is_match(&TABLE_HEADER, line) {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        let Some(pattern) = TABLE_ROW.as_ref() else {
            continue;
        };
        if let Some(captures) = pattern.captures(line) {
            report.types.push(HeapType {
                bytes: number(&captures[1]),
                count: number(&captures[2]),
                name: captures[3].to_owned(),
            });
        }
    }
    report
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Compares two snapshots type by type; types that did not change are left out, the biggest byte change first.
pub fn diff_heaps(before: &HeapReport, after: &HeapReport) -> HeapDiff {
    let mut order: Vec<String> = Vec::new();
    let mut rows: HashMap<String, HeapDiffRow> = HashMap::new();
    let blank = |name: &str| HeapDiffRow {
        name: name.to_owned(),
        count_before: 0,
        count_after: 0,
        count_delta: 0,
        bytes_before: 0,
        bytes_after: 0,
        bytes_delta: 0,
    };
    for heap_type in &before.types {
        if !rows.contains_key(&heap_type.name) {
            order.push(heap_type.name.clone());
        }
        let row = HeapDiffRow {
            count_before: signed(heap_type.count),
            bytes_before: signed(heap_type.bytes),
            ..blank(&heap_type.name)
        };
        rows.insert(heap_type.name.clone(), row);
    }
    for heap_type in &after.types {
        if !rows.contains_key(&heap_type.name) {
            order.push(heap_type.name.clone());
        }
        let mut row = rows
            .remove(&heap_type.name)
            .unwrap_or_else(|| blank(&heap_type.name));
        row.count_after = signed(heap_type.count);
        row.bytes_after = signed(heap_type.bytes);
        rows.insert(heap_type.name.clone(), row);
    }
    let mut list: Vec<HeapDiffRow> = order
        .iter()
        .filter_map(|name| rows.get(name).cloned())
        .map(|row| HeapDiffRow {
            count_delta: row.count_after - row.count_before,
            bytes_delta: row.bytes_after - row.bytes_before,
            ..row
        })
        .filter(|row| row.count_delta != 0 || row.bytes_delta != 0)
        .collect();
    list.sort_by(|a, b| {
        b.bytes_delta
            .abs()
            .cmp(&a.bytes_delta.abs())
            .then(b.count_delta.abs().cmp(&a.count_delta.abs()))
    });
    let objects_added = list.iter().map(|row| row.count_delta.max(0)).sum();
    list.truncate(MAX_DIFF_ROWS);
    HeapDiff {
        bytes_delta: signed(after.total_bytes) - signed(before.total_bytes),
        objects_added,
        rows: list,
    }
}
