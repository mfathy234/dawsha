//! `dotnet-counters collect --format json`, read as it grows and folded into one sample per second.

use crate::pattern::Pattern;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

const MEGABYTE: f64 = 1_048_576.0;

/// The counters the profiler charts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterKey {
    Cpu,
    Memory,
    Gc0,
    Gc1,
    Gc2,
    Alloc,
    CpuTime,
    CpuCount,
}

/// One chart point: a second of counter values. Unset counters stay `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CounterSample {
    pub seq: u64,
    pub cpu: Option<f64>,
    /// Working set in MB.
    pub memory: Option<f64>,
    pub gc0: Option<f64>,
    pub gc1: Option<f64>,
    pub gc2: Option<f64>,
    /// Allocation rate in MB per second.
    pub alloc: Option<f64>,
}

/// One counter reading: its time (the first 19 characters of the timestamp), key and value.
#[derive(Clone, Debug, PartialEq)]
pub struct CounterRow {
    pub time: String,
    pub key: CounterKey,
    pub value: f64,
}

static EVENT: Pattern = LazyLock::new(|| Regex::new(r#"\{(?:[^{}"]|"(?:[^"\\]|\\.)*")*\}"#).ok());

/// Which chart a counter name belongs to, in both naming styles (`CPU Usage (%)` and the `dotnet.*` names).
pub fn counter_key(name: &str) -> Option<CounterKey> {
    let lower = name.to_lowercase();
    let gc = |generation: &str, alt: &str| {
        (lower.contains(generation) || lower.contains(alt))
            && (lower.contains("collections") || lower.contains("gc count"))
    };
    if lower.contains("dotnet.process.cpu.time") {
        Some(CounterKey::CpuTime)
    } else if lower.contains("dotnet.process.cpu.count") {
        Some(CounterKey::CpuCount)
    } else if lower.contains("cpu usage") {
        Some(CounterKey::Cpu)
    } else if lower.contains("working set") || lower.contains("process.memory.working_set") {
        Some(CounterKey::Memory)
    } else if gc("gen 0 gc count", "gc.heap.generation=gen0") {
        Some(CounterKey::Gc0)
    } else if gc("gen 1 gc count", "gc.heap.generation=gen1") {
        Some(CounterKey::Gc1)
    } else if gc("gen 2 gc count", "gc.heap.generation=gen2") {
        Some(CounterKey::Gc2)
    } else if lower.contains("allocation rate") || lower.contains("heap.total_allocated") {
        Some(CounterKey::Alloc)
    } else {
        None
    }
}

/// Reads the `Events` objects that are complete so far in a `--format json` text. `consumed` is the byte length they cover.
pub fn parse_counter_json(text: &str) -> (Vec<CounterRow>, usize) {
    let mut rows = Vec::new();
    let mut consumed = 0;
    let Some(pattern) = EVENT.as_ref() else {
        return (rows, consumed);
    };
    for found in pattern.find_iter(text) {
        consumed = found.end();
        let Ok(event) = serde_json::from_str::<Value>(found.as_str()) else {
            continue;
        };
        let (Some(timestamp), Some(name), Some(value)) = (
            event.get("timestamp").and_then(Value::as_str),
            event.get("name").and_then(Value::as_str),
            event.get("value").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let tags = event.get("tags").and_then(Value::as_str).unwrap_or("");
        let label = if tags.is_empty() {
            name.to_owned()
        } else {
            format!("{name}[{tags}]")
        };
        let Some(key) = counter_key(&label) else {
            continue;
        };
        let value = if key == CounterKey::Memory && label.contains("(By)") {
            value / MEGABYTE
        } else {
            value
        };
        rows.push(CounterRow {
            time: timestamp.chars().take(19).collect(),
            key,
            value,
        });
    }
    (rows, consumed)
}

/// Rows that share a time become one sample. Allocation bytes become MB; CPU time rates become a percent of all cores.
pub fn fold_samples(rows: &[CounterRow], first_seq: u64) -> Vec<CounterSample> {
    let mut samples: Vec<(CounterSample, f64, f64)> = Vec::new();
    let mut time: Option<&str> = None;
    for row in rows {
        if time != Some(row.time.as_str()) {
            samples.push((
                CounterSample {
                    seq: first_seq + samples.len() as u64,
                    ..CounterSample::default()
                },
                0.0,
                1.0,
            ));
            time = Some(row.time.as_str());
        }
        let Some(current) = samples.last_mut() else {
            continue;
        };
        match row.key {
            CounterKey::CpuTime => current.1 += row.value,
            CounterKey::CpuCount => current.2 = row.value.max(1.0),
            CounterKey::Alloc => current.0.alloc = Some(row.value / MEGABYTE),
            CounterKey::Cpu => current.0.cpu = Some(row.value),
            CounterKey::Memory => current.0.memory = Some(row.value),
            CounterKey::Gc0 => current.0.gc0 = Some(row.value),
            CounterKey::Gc1 => current.0.gc1 = Some(row.value),
            CounterKey::Gc2 => current.0.gc2 = Some(row.value),
        }
    }
    samples
        .into_iter()
        .map(|(mut sample, cpu_time, cpu_count)| {
            if cpu_time > 0.0 {
                sample.cpu = Some((cpu_time * 100.0 / cpu_count).min(100.0));
            }
            sample
        })
        .collect()
}
