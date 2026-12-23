//! Timed terminal replay data and controls, with idle gaps compressed for playback.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::Snapshot;
use dawsha_terminal::screen::Screen;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Instant;

const MAX_CAST_BYTES: usize = 33 * 1024 * 1024;
const IDLE_CAP_MS: f64 = 1_000.0;

#[derive(Debug, Clone)]
struct Event {
    recorded_ms: f64,
    playback_ms: f64,
    data: EventData,
}

#[derive(Debug, Clone)]
enum EventData {
    Output(String),
    Resize(u16, u16),
    Marker(String),
}

/// A visible replay marker from the cast stream.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayMarker {
    /// Position in playback time, in milliseconds.
    pub at_ms: f64,
    /// The marker kind from the recording.
    pub kind: String,
}

/// One text match in a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplaySearchHit {
    /// Playback position where the matching output was written.
    pub at_ms: f64,
    /// Matching terminal line.
    pub line: String,
}

/// The window's current replay position, terminal screen, and playback controls.
pub struct Replay {
    /// The recording being played.
    pub id: String,
    /// The title shown above the terminal.
    pub title: String,
    /// The session's agent name.
    pub agent: String,
    /// Whether playback is moving.
    pub playing: bool,
    /// Current playback time in milliseconds.
    pub position_ms: f64,
    /// Total playback time in milliseconds.
    pub total_ms: f64,
    /// Playback multiplier: 1, 4, or 16.
    pub speed: u8,
    /// Whether idle gaps are compressed to one second.
    pub skip_idle: bool,
    /// Recorded markers that can be clicked to seek.
    pub markers: Vec<ReplayMarker>,
    events: Arc<Vec<Event>>,
    next_event: usize,
    screen: Option<Screen>,
    cached_snapshot: Snapshot,
    initial_cols: u16,
    initial_rows: u16,
    recorded_end_ms: f64,
    last_tick: Instant,
}

impl std::fmt::Debug for Replay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Replay")
            .field("id", &self.id)
            .field("position_ms", &self.position_ms)
            .field("total_ms", &self.total_ms)
            .finish()
    }
}

/// Parsed recording events that can safely cross from a worker task to the window thread.
#[derive(Debug, Clone)]
pub struct ParsedReplay {
    id: String,
    title: String,
    agent: String,
    events: Vec<Event>,
    markers: Vec<ReplayMarker>,
    initial_cols: u16,
    initial_rows: u16,
    recorded_end_ms: f64,
}

/// Latest target shared between the window and one active replay worker.
pub struct ReplaySeekTarget {
    request: AtomicU64,
    position: AtomicU64,
    skip_idle: AtomicU8,
}

impl ReplaySeekTarget {
    /// Creates a target for the first seek request.
    pub fn new(request: u64, position: f64) -> Self {
        Self {
            request: AtomicU64::new(request),
            position: AtomicU64::new(position.to_bits()),
            skip_idle: AtomicU8::new(0),
        }
    }

    /// Replaces the pending position with a newer drag target.
    pub fn seek(&self, request: u64, position: f64) {
        self.position.store(position.to_bits(), Ordering::Relaxed);
        self.request.store(request, Ordering::Release);
    }

    /// Replaces idle compression and position with a newer request.
    pub fn set_skip_idle(&self, request: u64, position: f64, skip_idle: bool) {
        self.position.store(position.to_bits(), Ordering::Relaxed);
        self.skip_idle
            .store(if skip_idle { 2 } else { 1 }, Ordering::Relaxed);
        self.request.store(request, Ordering::Release);
    }

    /// Returns the newest request, target, and optional idle-compression setting.
    pub fn latest(&self) -> (u64, f64, Option<bool>) {
        let request = self.request.load(Ordering::Acquire);
        let position = f64::from_bits(self.position.load(Ordering::Relaxed));
        let skip_idle = match self.skip_idle.swap(0, Ordering::AcqRel) {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        };
        (request, position, skip_idle)
    }

    /// Returns the currently requested sequence number without changing its settings.
    pub fn request(&self) -> u64 {
        self.request.load(Ordering::Acquire)
    }

    /// Reads the newest target and setting without consuming them.
    pub fn pending(&self) -> (u64, f64, Option<bool>) {
        let request = self.request.load(Ordering::Acquire);
        let position = f64::from_bits(self.position.load(Ordering::Relaxed));
        let skip_idle = match self.skip_idle.load(Ordering::Relaxed) {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        };
        (request, position, skip_idle)
    }
}

impl Replay {
    /// Creates a cheap worker copy that shares parsed events and starts from a fresh screen.
    pub fn worker_copy(&self) -> Self {
        let screen = Screen::new(self.initial_cols, self.initial_rows);
        let cached_snapshot = screen.snapshot(SessionId(1), 1, 0);
        Self {
            id: self.id.clone(),
            title: self.title.clone(),
            agent: self.agent.clone(),
            playing: self.playing,
            position_ms: 0.0,
            total_ms: self.total_ms,
            speed: self.speed,
            skip_idle: self.skip_idle,
            markers: self.markers.clone(),
            events: Arc::clone(&self.events),
            next_event: 0,
            screen: Some(screen),
            cached_snapshot,
            initial_cols: self.initial_cols,
            initial_rows: self.initial_rows,
            recorded_end_ms: self.recorded_end_ms,
            last_tick: self.last_tick,
        }
    }

    /// Builds a view-only placeholder while the worker owns this replay's terminal.
    pub fn pending_placeholder(&self) -> Self {
        Self {
            id: self.id.clone(),
            title: self.title.clone(),
            agent: self.agent.clone(),
            playing: self.playing,
            position_ms: self.position_ms,
            total_ms: self.total_ms,
            speed: self.speed,
            skip_idle: self.skip_idle,
            markers: self.markers.clone(),
            events: Arc::clone(&self.events),
            next_event: self.next_event,
            screen: None,
            cached_snapshot: self.snapshot(),
            initial_cols: self.initial_cols,
            initial_rows: self.initial_rows,
            recorded_end_ms: self.recorded_end_ms,
            last_tick: self.last_tick,
        }
    }
    /// Parses bounded asciicast v2 text and creates a paused replay at the start.
    pub fn parse(
        id: String,
        title: String,
        agent: String,
        cast: &str,
    ) -> Result<ParsedReplay, String> {
        if cast.len() > MAX_CAST_BYTES {
            return Err("This recording is too large to replay.".into());
        }
        let mut lines = cast.lines();
        let header = lines
            .next()
            .ok_or_else(|| "This recording has no terminal header.".to_string())?;
        let header: Value = serde_json::from_str(header)
            .map_err(|_| "This recording has an invalid terminal header.".to_string())?;
        let cols = dimension(&header, "width", 80);
        let rows = dimension(&header, "height", 24);
        let mut events = Vec::new();
        let mut markers = Vec::new();
        let mut recorded = 0.0_f64;
        let mut playback = 0.0_f64;
        let mut permissions = crate::replay_text::Permissions::default();
        for line in lines {
            let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(at) = parts.first().and_then(Value::as_f64) else {
                continue;
            };
            let Some(kind) = parts.get(1).and_then(Value::as_str) else {
                continue;
            };
            let Some(data) = parts.get(2).and_then(Value::as_str) else {
                continue;
            };
            let at_ms = (at.max(0.0) * 1_000.0).max(recorded);
            playback += if events.is_empty() {
                at_ms.min(IDLE_CAP_MS)
            } else {
                (at_ms - recorded).min(IDLE_CAP_MS)
            };
            recorded = at_ms;
            let data = match kind {
                "o" => EventData::Output(data.to_string()),
                "r" => match parse_resize(data) {
                    Some((cols, rows)) => EventData::Resize(cols, rows),
                    None => continue,
                },
                "m" => {
                    if !matches!(
                        data,
                        "prompt" | "permission" | "exit" | "paused" | "resumed" | "truncated"
                    ) {
                        continue;
                    }
                    markers.push(ReplayMarker {
                        at_ms: playback,
                        kind: data.to_string(),
                    });
                    EventData::Marker(data.to_string())
                }
                _ => continue,
            };
            let asked = matches!(&data, EventData::Output(text) if permissions.asked(at_ms, text));
            events.push(Event {
                recorded_ms: at_ms,
                playback_ms: playback,
                data,
            });
            if asked {
                markers.push(ReplayMarker {
                    at_ms: playback,
                    kind: "permission".into(),
                });
                events.push(Event {
                    recorded_ms: at_ms,
                    playback_ms: playback,
                    data: EventData::Marker("permission".into()),
                });
            }
        }
        Ok(ParsedReplay {
            id,
            title,
            agent,
            events,
            markers,
            initial_cols: cols,
            initial_rows: rows,
            recorded_end_ms: recorded,
        })
    }

    /// Builds the playback model from parsed events without reading or parsing the cast file.
    pub fn from_parsed(id: String, title: String, agent: String, parsed: ParsedReplay) -> Self {
        let last_recorded = parsed.events.last().map_or(0.0, |event| event.recorded_ms);
        let last_playback = parsed.events.last().map_or(0.0, |event| event.playback_ms);
        let total_ms =
            last_playback + (parsed.recorded_end_ms - last_recorded).clamp(0.0, IDLE_CAP_MS);
        let screen = Screen::new(parsed.initial_cols, parsed.initial_rows);
        let cached_snapshot = screen.snapshot(SessionId(1), 1, 0);
        Self {
            id: if id.is_empty() { parsed.id.clone() } else { id },
            title: if title.is_empty() {
                parsed.title.clone()
            } else {
                title
            },
            agent: if agent.is_empty() {
                parsed.agent.clone()
            } else {
                agent
            },
            playing: false,
            position_ms: 0.0,
            total_ms,
            speed: 4,
            skip_idle: true,
            markers: parsed.markers,
            events: Arc::new(parsed.events),
            next_event: 0,
            screen: Some(screen),
            cached_snapshot,
            initial_cols: parsed.initial_cols,
            initial_rows: parsed.initial_rows,
            recorded_end_ms: parsed.recorded_end_ms,
            last_tick: Instant::now(),
        }
    }

    /// Starts or pauses playback. Starting at the end seeks to the beginning first.
    pub fn set_playing(&mut self, playing: bool, now: Instant) {
        if playing && self.position_ms >= self.total_ms {
            self.seek_to(0.0);
        }
        self.last_tick = now;
        self.playing = playing;
    }

    /// Sets the speed to one of the supported multipliers.
    pub fn set_speed(&mut self, speed: u8) {
        if matches!(speed, 1 | 4 | 16) {
            self.speed = speed;
        }
    }

    /// Rebuilds playback timing with or without compressed idle gaps.
    pub fn set_skip_idle(&mut self, skip_idle: bool) {
        if self.skip_idle == skip_idle {
            return;
        }
        let current_event = self.next_event.checked_sub(1);
        self.skip_idle = skip_idle;
        let mut previous = 0.0;
        let mut playback = 0.0;
        let events = Arc::make_mut(&mut self.events);
        for event in events.iter_mut() {
            let gap = (event.recorded_ms - previous).max(0.0);
            playback += if skip_idle { gap.min(IDLE_CAP_MS) } else { gap };
            event.playback_ms = playback;
            previous = event.recorded_ms;
        }
        self.markers = self
            .events
            .iter()
            .filter_map(|event| match &event.data {
                EventData::Marker(kind) => Some(ReplayMarker {
                    at_ms: event.playback_ms,
                    kind: kind.clone(),
                }),
                _ => None,
            })
            .collect();
        let tail = (self.recorded_end_ms - previous).max(0.0);
        self.total_ms = playback
            + if skip_idle {
                tail.min(IDLE_CAP_MS)
            } else {
                tail
            };
        let position = current_event
            .and_then(|index| self.events.get(index))
            .map_or(0.0, |event| event.playback_ms);
        self.seek_to(position);
    }

    /// Extends playback to include the recorded session's final duration.
    pub fn extend_duration(&mut self, duration_ms: f64) {
        self.recorded_end_ms = duration_ms.max(self.recorded_end_ms);
        let last_recorded = self.events.last().map_or(0.0, |event| event.recorded_ms);
        let last_playback = self.events.last().map_or(0.0, |event| event.playback_ms);
        let tail = (duration_ms.max(last_recorded) - last_recorded).max(0.0);
        self.total_ms = last_playback
            + if self.skip_idle {
                tail.min(IDLE_CAP_MS)
            } else {
                tail
            };
    }

    /// Seeks to a playback time, applying or replaying terminal events as needed.
    pub fn seek_to(&mut self, position_ms: f64) {
        let position = position_ms.clamp(0.0, self.total_ms);
        let current = self
            .next_event
            .checked_sub(1)
            .and_then(|index| self.events.get(index))
            .map_or(0.0, |event| event.playback_ms);
        if position < current {
            self.screen = Some(Screen::new(self.initial_cols, self.initial_rows));
            self.next_event = 0;
        }
        self.position_ms = position;
        let Some(screen) = self.screen.as_mut() else {
            return;
        };
        while let Some(event) = self.events.get(self.next_event) {
            if event.playback_ms > self.position_ms {
                break;
            }
            apply(screen, event);
            self.next_event += 1;
        }
        if let Some(screen) = self.screen.as_ref() {
            self.cached_snapshot = screen.snapshot(
                SessionId(1),
                1,
                u64::try_from(self.next_event).unwrap_or(u64::MAX),
            );
        }
    }

    /// Seeks to a fraction of the full recording; values outside zero through one are clamped.
    pub fn seek_fraction(&mut self, share: f64) {
        self.seek_to(self.total_ms * share.clamp(0.0, 1.0));
    }

    /// Advances terminal output up to `now` and stops when the recording ends.
    pub fn advance(&mut self, now: Instant) {
        if self.playing {
            let elapsed = now.duration_since(self.last_tick).as_secs_f64() * 1_000.0;
            self.position_ms =
                (self.position_ms + elapsed * f64::from(self.speed)).min(self.total_ms);
            let Some(screen) = self.screen.as_mut() else {
                self.last_tick = now;
                return;
            };
            while let Some(event) = self.events.get(self.next_event) {
                if event.playback_ms > self.position_ms {
                    break;
                }
                apply(screen, event);
                self.next_event += 1;
            }
            if self.position_ms >= self.total_ms {
                self.playing = false;
            }
        }
        self.last_tick = now;
        if let Some(screen) = self.screen.as_ref() {
            self.cached_snapshot = screen.snapshot(
                SessionId(1),
                1,
                u64::try_from(self.next_event).unwrap_or(u64::MAX),
            );
        }
    }

    /// The recorded length, idle time included, in milliseconds.
    pub fn recorded_total_ms(&self) -> f64 {
        self.recorded_end_ms
    }

    /// The time from the recording shown at the current playback position.
    pub fn recorded_position_ms(&self) -> f64 {
        self.next_event
            .checked_sub(1)
            .and_then(|index| self.events.get(index))
            .map_or(0.0, |event| event.recorded_ms)
    }

    /// The visible terminal screen at the current playback position.
    pub fn snapshot(&self) -> Snapshot {
        let Some(screen) = self.screen.as_ref() else {
            return self.cached_snapshot.clone();
        };
        let seq = u64::try_from(self.next_event).unwrap_or(u64::MAX);
        screen.snapshot(SessionId(1), 1, seq)
    }

    /// Whether this replay holds its terminal; a placeholder left by a failed seek does not.
    pub fn has_screen(&self) -> bool {
        self.screen.is_some()
    }

    /// A replay that can be moved: this one's events on a fresh screen.
    pub fn with_screen(&self) -> Self {
        self.worker_copy()
    }

    /// A search of this recording's output that can run on another thread.
    pub fn searcher(&self) -> impl Fn(&str) -> Vec<ReplaySearchHit> + Send + 'static {
        let events = Arc::clone(&self.events);
        move |query| search_events(&events, query)
    }

    /// Searches recorded terminal output without changing playback.
    pub fn search(&self, query: &str) -> Vec<ReplaySearchHit> {
        search_events(&self.events, query)
    }
}

impl ParsedReplay {
    /// Extends playback to include the recording's final duration.
    pub fn extend_duration(&mut self, duration_ms: f64) {
        self.recorded_end_ms = duration_ms.max(self.recorded_end_ms);
    }
}

fn search_events(events: &[Event], query: &str) -> Vec<ReplaySearchHit> {
    let outputs = events.iter().filter_map(|event| match &event.data {
        EventData::Output(text) => Some((event.playback_ms, text.as_str())),
        _ => None,
    });
    crate::replay_text::search(outputs, query)
        .into_iter()
        .map(|(at_ms, line)| ReplaySearchHit { at_ms, line })
        .collect()
}

fn apply(screen: &mut Screen, event: &Event) {
    match &event.data {
        EventData::Output(text) => screen.feed(text.as_bytes()),
        EventData::Resize(cols, rows) => screen.resize(*cols, *rows),
        EventData::Marker(_) => {}
    }
}

fn dimension(header: &Value, name: &str, fallback: u16) -> u16 {
    let limit = if name == "width" { 1_000 } else { 500 };
    header
        .get(name)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .filter(|value| *value > 0)
        .unwrap_or(fallback)
        .min(limit)
}

fn parse_resize(text: &str) -> Option<(u16, u16)> {
    let (cols, rows) = text.split_once('x')?;
    let cols = cols.parse::<u16>().ok()?;
    let rows = rows.parse::<u16>().ok()?;
    (cols >= 2 && rows >= 1).then_some((cols.min(1_000), rows.min(500)))
}
