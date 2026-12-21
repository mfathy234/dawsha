//! Turns a speedscope export (as dotnet-trace writes it) into one compact call tree plus a hot-spot list. Pure, so the app and tests share it.

use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

use crate::pattern::{is_match, Pattern};

/// Where a frame comes from: 0 app code, 1 framework, 2 data and I/O, 3 runtime.
pub type FrameKind = u8;
/// The labels of the frame kinds, by kind.
pub const FRAME_KIND_LABELS: [&str; 4] = ["App code", "Framework", "Data and I/O", "Runtime"];

/// One node: name index, kind, total ms, self ms, parent node index (-1 for the root). Parents always come before their children.
pub type FlameRow = (usize, FrameKind, f64, f64, i64);

/// A method with the time it spent on its own and with its callees.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HotSpot {
    pub name: String,
    pub kind: FrameKind,
    pub self_ms: f64,
    pub total_ms: f64,
}

/// The call tree of a trace, capped in size.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FlameData {
    pub names: Vec<String>,
    pub rows: Vec<FlameRow>,
    pub total_ms: f64,
    pub threads: usize,
    pub samples: usize,
    pub hot: Vec<HotSpot>,
    /// Small branches were folded into their parent to keep the tree under the node cap.
    pub truncated: bool,
}

pub const MAX_FLAME_NODES: usize = 20_000;
pub const MAX_HOT_SPOTS: usize = 1_000;

static IO: Pattern = LazyLock::new(|| {
    Regex::new(r"(?i)^(System\.(IO|Net|Data|Threading\.Tasks\.Dataflow)|Microsoft\.(Data|EntityFrameworkCore)|Npgsql|MySql|StackExchange\.Redis|Dapper|Oracle|Mongo|RabbitMQ|Azure\.)").ok()
});
static FRAMEWORK: Pattern = LazyLock::new(|| {
    Regex::new(r"(?i)^(System|Microsoft|Newtonsoft|Serilog|AutoMapper|MediatR|FluentValidation)\b")
        .ok()
});
static RUNTIME: Pattern = LazyLock::new(|| {
    Regex::new(r"(?i)^(\[|UNMANAGED|libcoreclr|coreclr|clrjit|libclrjit|ntdll|kernel32|libc\b|libpthread|Thread\b|Process\b|Runtime\b|JIT|GC\b|\(Non-Activition\)|Unknown)|\.dll!|\.so!|^(CORINFO|Dotnet|DOTNET)").ok()
});

/// The kind of a frame, from its name.
pub fn classify_frame(name: &str) -> FrameKind {
    if is_match(&RUNTIME, name) {
        3
    } else if is_match(&IO, name) {
        2
    } else if is_match(&FRAMEWORK, name) {
        1
    } else {
        0
    }
}

/// Milliseconds in one unit of a speedscope profile.
fn unit_to_ms(unit: &str) -> f64 {
    match unit {
        "nanoseconds" => 1e-6,
        "microseconds" => 1e-3,
        "seconds" => 1000.0,
        _ => 1.0,
    }
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// The call tree while it is built: one node per distinct path of frames.
struct Tree {
    frame: Vec<i64>,
    parent: Vec<usize>,
    self_ms: Vec<f64>,
    children: HashMap<(usize, i64), usize>,
}

impl Tree {
    fn new() -> Self {
        Self {
            frame: vec![-1],
            parent: vec![0],
            self_ms: vec![0.0],
            children: HashMap::new(),
        }
    }

    fn child(&mut self, parent: usize, frame: i64) -> usize {
        if let Some(found) = self.children.get(&(parent, frame)) {
            return *found;
        }
        let id = self.frame.len();
        self.frame.push(frame);
        self.parent.push(parent);
        self.self_ms.push(0.0);
        self.children.insert((parent, frame), id);
        id
    }
}

fn frame_index(value: &Value) -> i64 {
    value.as_i64().unwrap_or(-1)
}

/// Reads a speedscope file's frames and profiles into a tree. Malformed rows are skipped.
pub fn parse_speedscope(file: &Value) -> FlameData {
    let frames: Vec<String> = file
        .pointer("/shared/frames")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|frame| {
                    frame
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                })
                .collect()
        })
        .unwrap_or_default();
    let profiles: Vec<Value> = file
        .get("profiles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut tree = Tree::new();
    let mut samples = 0usize;
    for profile in &profiles {
        let scale = unit_to_ms(
            profile
                .get("unit")
                .and_then(Value::as_str)
                .unwrap_or("milliseconds"),
        );
        match profile.get("type").and_then(Value::as_str) {
            Some("evented") => samples += add_evented(&mut tree, profile, scale),
            Some("sampled") => samples += add_sampled(&mut tree, profile, scale),
            _ => {}
        }
    }
    finish(&tree, &frames, profiles.len(), samples)
}

fn add_evented(tree: &mut Tree, profile: &Value, scale: f64) -> usize {
    let events = profile
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut stack: Vec<usize> = vec![0];
    let mut last: Option<f64> = None;
    for event in &events {
        let at = event.get("at").and_then(Value::as_f64).unwrap_or(0.0) * scale;
        if let Some(previous) = last {
            if at > previous {
                let top = stack.last().copied().unwrap_or(0);
                tree.self_ms[top] += at - previous;
            }
        }
        last = Some(at);
        match event.get("type").and_then(Value::as_str) {
            Some("O") => {
                let top = stack.last().copied().unwrap_or(0);
                let node = tree.child(top, frame_index(event.get("frame").unwrap_or(&Value::Null)));
                stack.push(node);
            }
            Some("C") if stack.len() > 1 => {
                stack.pop();
            }
            _ => {}
        }
    }
    events.len()
}

fn add_sampled(tree: &mut Tree, profile: &Value, scale: f64) -> usize {
    let samples = profile
        .get("samples")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let weights = profile
        .get("weights")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for (index, sample) in samples.iter().enumerate() {
        let mut node = 0;
        for frame in sample.as_array().map(Vec::as_slice).unwrap_or(&[]) {
            node = tree.child(node, frame_index(frame));
        }
        let weight = weights.get(index).and_then(Value::as_f64).unwrap_or(1.0);
        tree.self_ms[node] += weight * scale;
    }
    samples.len()
}

fn finish(tree: &Tree, frames: &[String], threads: usize, samples: usize) -> FlameData {
    let count = tree.frame.len();
    let mut total = tree.self_ms.clone();
    for index in (1..count).rev() {
        total[tree.parent[index]] += total[index];
    }
    let hot = hot_spots(tree, &total, frames);
    let (keep, truncated) = prune(&total, &tree.parent, MAX_FLAME_NODES);
    let mut remap: HashMap<usize, usize> = HashMap::new();
    let mut names = vec!["All threads".to_owned()];
    let mut name_index: HashMap<i64, usize> = HashMap::new();
    let mut rows: Vec<FlameRow> = Vec::new();
    for index in 0..count {
        if !keep[index] {
            continue;
        }
        let mut name = 0;
        let mut kind: FrameKind = 3;
        if index > 0 {
            let frame = tree.frame[index];
            let label = frame_label(frames, frame);
            name = match name_index.get(&frame) {
                Some(existing) => *existing,
                None => {
                    names.push(label.clone());
                    name_index.insert(frame, names.len() - 1);
                    names.len() - 1
                }
            };
            kind = classify_frame(&label);
        }
        let parent = if index == 0 {
            -1
        } else {
            remap.get(&tree.parent[index]).map_or(0, |at| *at as i64)
        };
        remap.insert(index, rows.len());
        rows.push((
            name,
            kind,
            round3(total[index]),
            round3(tree.self_ms[index]),
            parent,
        ));
    }
    FlameData {
        names,
        rows,
        total_ms: round3(total[0]),
        threads,
        samples,
        hot,
        truncated,
    }
}

fn frame_label(frames: &[String], frame: i64) -> String {
    usize::try_from(frame)
        .ok()
        .and_then(|index| frames.get(index))
        .cloned()
        .unwrap_or_else(|| format!("frame {frame}"))
}

/// Keeps the biggest `cap` nodes. A parent's total is never below its child's, so the kept set is always a connected tree.
fn prune(total: &[f64], parent: &[usize], cap: usize) -> (Vec<bool>, bool) {
    let count = total.len();
    let mut keep = vec![true; count];
    if count <= cap {
        return (keep, false);
    }
    let mut sorted: Vec<f64> = total[1..].to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let threshold = sorted.get(cap.saturating_sub(2)).copied().unwrap_or(0.0);
    for index in 1..count {
        keep[index] = total[index] > threshold || (total[index] == threshold && threshold > 0.0);
    }
    for index in 1..count {
        if keep[index] && !keep[parent[index]] {
            keep[index] = false;
        }
    }
    let mut kept = keep.iter().filter(|flag| **flag).count();
    for index in (1..count).rev() {
        if kept <= cap {
            break;
        }
        if keep[index] && total[index] == threshold {
            keep[index] = false;
            kept -= 1;
        }
    }
    (keep, true)
}

/// Adds each frame's self and total time over the tree, counting a frame's total once per stack it sits in.
fn hot_spots(tree: &Tree, total: &[f64], frames: &[String]) -> Vec<HotSpot> {
    let count = tree.frame.len();
    let mut head: Vec<Option<usize>> = vec![None; count];
    let mut next: Vec<Option<usize>> = vec![None; count];
    for index in (1..count).rev() {
        next[index] = head[tree.parent[index]];
        head[tree.parent[index]] = Some(index);
    }
    let mut order: Vec<i64> = Vec::new();
    let mut by_frame: HashMap<i64, (f64, f64)> = HashMap::new();
    let mut active: HashMap<i64, i64> = HashMap::new();
    let mut stack: Vec<(usize, Option<usize>)> = vec![(0, head[0])];
    while let Some(top) = stack.last().copied() {
        let (node, child) = top;
        let Some(current) = child else {
            stack.pop();
            if node > 0 {
                let frame = tree.frame[node];
                let open = active.get(&frame).copied().unwrap_or(1);
                active.insert(frame, open - 1);
            }
            continue;
        };
        if let Some(last) = stack.last_mut() {
            last.1 = next[current];
        }
        let frame = tree.frame[current];
        if !by_frame.contains_key(&frame) {
            order.push(frame);
        }
        let entry = by_frame.entry(frame).or_insert((0.0, 0.0));
        entry.0 += tree.self_ms[current];
        if active.get(&frame).copied().unwrap_or(0) == 0 {
            entry.1 += total[current];
        }
        *active.entry(frame).or_insert(0) += 1;
        stack.push((current, head[current]));
    }
    let mut list: Vec<HotSpot> = order
        .iter()
        .filter_map(|frame| {
            let (self_ms, total_ms) = by_frame.get(frame).copied()?;
            if self_ms <= 0.0 {
                return None;
            }
            let name = frame_label(frames, *frame);
            Some(HotSpot {
                kind: classify_frame(&name),
                name,
                self_ms: round3(self_ms),
                total_ms: round3(total_ms),
            })
        })
        .collect();
    list.sort_by(|a, b| b.self_ms.total_cmp(&a.self_ms));
    list.truncate(MAX_HOT_SPOTS);
    list
}
