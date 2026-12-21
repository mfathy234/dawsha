//! Rolling CPU and memory history for the resource monitor: fine samples for five minutes, averaged ones for fifteen (shared/serviceHistory.ts).

use std::collections::{HashMap, VecDeque};

use crate::error::{ServiceError, ServiceResult};
use crate::numeric::count_to_f64;

/// Milliseconds between resource samples.
pub const SAMPLE_INTERVAL_MS: i64 = 2000;
/// Points kept per series in each ring.
pub const SERIES_POINTS: usize = 150;
/// Fine samples averaged into one coarse point.
pub const COARSE_EVERY: usize = 3;
/// Most series tracked at once.
pub const MAX_SERIES: usize = 32;

/// A history window offered by the Performance page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryRange {
    /// The most recent minute.
    Minute,
    /// The most recent five minutes.
    #[default]
    FiveMinutes,
    /// The most recent fifteen minutes.
    FifteenMinutes,
}

impl HistoryRange {
    /// The label shown by the Performance page.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Minute => "Last 60 seconds",
            Self::FiveMinutes => "Last 5 minutes",
            Self::FifteenMinutes => "Last 15 minutes",
        }
    }

    /// The length of the window in seconds.
    pub const fn seconds(self) -> i64 {
        match self {
            Self::Minute => 60,
            Self::FiveMinutes => 300,
            Self::FifteenMinutes => 900,
        }
    }
}

/// The Performance page's selected history range and sampling state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PerformanceControls {
    range: HistoryRange,
    paused: bool,
}

impl PerformanceControls {
    /// The selected history range.
    pub const fn range(self) -> HistoryRange {
        self.range
    }

    /// Selects the history range shown by the graph.
    pub fn set_range(&mut self, range: HistoryRange) {
        self.range = range;
    }

    /// Whether sampling is paused.
    pub const fn is_paused(self) -> bool {
        self.paused
    }

    /// Whether metric sampling should run.
    pub const fn sampling_enabled(self) -> bool {
        !self.paused
    }

    /// Stops metric sampling.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Resumes metric sampling.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// Toggles metric sampling between paused and running.
    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
    }
}

/// A fixed-size ring that drops the oldest entry when full.
#[derive(Debug, Clone)]
pub struct HistoryRing<T> {
    capacity: usize,
    items: VecDeque<T>,
}

impl<T> HistoryRing<T> {
    /// Creates a ring; a capacity of zero is refused.
    pub fn new(capacity: usize) -> ServiceResult<Self> {
        if capacity < 1 {
            return Err(ServiceError::new(
                "A history needs room for at least one sample.",
            ));
        }
        Ok(Self {
            capacity,
            items: VecDeque::with_capacity(capacity),
        })
    }

    /// Adds an item, dropping the oldest when the ring is full.
    pub fn push(&mut self, item: T) {
        self.items.push_back(item);
        if self.items.len() > self.capacity {
            self.items.pop_front();
        }
    }

    /// The items, oldest first.
    pub fn values(&self) -> Vec<&T> {
        self.items.iter().collect()
    }

    /// How many items are held.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True when nothing is held.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The room the ring was created with.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

/// One point of a series: when it was taken, its CPU share (if known) and its memory in megabytes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceSample {
    pub at: i64,
    pub cpu: Option<f64>,
    pub memory_mb: f64,
}

/// Latest, peak and average of a series.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeriesStats {
    pub latest: f64,
    pub peak: f64,
    pub average: f64,
}

/// One reading for a tracked series, keyed by pid and start time.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub key: String,
    pub memory_mb: f64,
    pub cpu: Option<f64>,
}

#[derive(Debug, Clone)]
struct Series {
    fine: HistoryRing<ResourceSample>,
    coarse: HistoryRing<ResourceSample>,
    pending: Vec<ResourceSample>,
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / count_to_f64(values.len())
}

fn new_series() -> ServiceResult<Series> {
    Ok(Series {
        fine: HistoryRing::new(SERIES_POINTS)?,
        coarse: HistoryRing::new(SERIES_POINTS)?,
        pending: Vec::new(),
    })
}

/// One series per service. The key carries the pid and start time, so a restarted process starts a fresh series. Nothing is persisted.
#[derive(Debug, Default)]
pub struct ServiceHistory {
    series: HashMap<String, Series>,
}

impl ServiceHistory {
    /// Creates an empty history.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records readings for the tracked keys and forgets series whose keys are no longer tracked.
    pub fn record(
        &mut self,
        at: i64,
        readings: &[Reading],
        tracked: &[String],
    ) -> ServiceResult<()> {
        for reading in readings {
            if !tracked.contains(&reading.key) {
                continue;
            }
            if !self.series.contains_key(&reading.key) {
                if self.series.len() >= MAX_SERIES {
                    continue;
                }
                self.series.insert(reading.key.clone(), new_series()?);
            }
            let Some(entry) = self.series.get_mut(&reading.key) else {
                continue;
            };
            let sample = ResourceSample {
                at,
                cpu: reading.cpu,
                memory_mb: reading.memory_mb,
            };
            entry.fine.push(sample);
            entry.pending.push(sample);
            if entry.pending.len() >= COARSE_EVERY {
                let cpus: Vec<f64> = entry.pending.iter().filter_map(|p| p.cpu).collect();
                let memory: Vec<f64> = entry.pending.iter().map(|p| p.memory_mb).collect();
                entry.coarse.push(ResourceSample {
                    at,
                    cpu: (!cpus.is_empty()).then(|| mean(&cpus)),
                    memory_mb: mean(&memory),
                });
                entry.pending.clear();
            }
        }
        self.series.retain(|key, _| tracked.contains(key));
        Ok(())
    }

    /// Samples taken in the last `seconds` up to `now`, oldest first. Windows longer than the fine ring's span use the averaged ring.
    pub fn window(&self, key: &str, seconds: i64, now: i64) -> Vec<ResourceSample> {
        let Some(entry) = self.series.get(key) else {
            return Vec::new();
        };
        let from = now - seconds * 1000;
        let span_seconds = i64::try_from(SERIES_POINTS).unwrap_or(0) * SAMPLE_INTERVAL_MS / 1000;
        let ring = if seconds > span_seconds {
            &entry.coarse
        } else {
            &entry.fine
        };
        ring.values()
            .into_iter()
            .copied()
            .filter(|sample| sample.at >= from)
            .collect()
    }

    /// Samples in one of the Performance page's offered history windows.
    pub fn window_range(&self, key: &str, range: HistoryRange, now: i64) -> Vec<ResourceSample> {
        self.window(key, range.seconds(), now)
    }

    /// Forgets every series.
    pub fn clear(&mut self) {
        self.series.clear();
    }
}

/// Latest, peak and average of a series, or `None` when it is empty.
pub fn series_stats(values: &[f64]) -> Option<SeriesStats> {
    let latest = *values.last()?;
    let peak = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some(SeriesStats {
        latest,
        peak,
        average: values.iter().sum::<f64>() / count_to_f64(values.len()),
    })
}

/// Upper edge of a graph: a round number above the peak, so a flat line does not sit on the border.
pub fn graph_ceiling(peak: f64, step: f64) -> f64 {
    step.max(((peak * 1.25) / step).ceil() * step)
}

fn one_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Points for a series laid across a `width` by `height` box, newest sample on the right edge and zero on the floor.
pub fn spark_points(
    values: &[f64],
    width: f64,
    height: f64,
    ceiling: f64,
    slots: usize,
) -> Vec<(f64, f64)> {
    if values.is_empty() || ceiling <= 0.0 {
        return Vec::new();
    }
    let step_x = if slots > 1 {
        width / count_to_f64(slots - 1)
    } else {
        0.0
    };
    let offset = slots.saturating_sub(values.len());
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let x = count_to_f64(offset + index) * step_x;
            let y = height - height * (value.max(0.0) / ceiling).min(1.0);
            (one_decimal(x), one_decimal(y))
        })
        .collect()
}

/// SVG path data for points from `spark_points`.
pub fn line_path(points: &[(f64, f64)]) -> String {
    points
        .iter()
        .enumerate()
        .map(|(index, (x, y))| format!("{}{} {}", if index == 0 { 'M' } else { 'L' }, x, y))
        .collect::<Vec<_>>()
        .join(" ")
}
