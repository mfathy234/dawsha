//! A recording replay: timed asciicast output applied to the same terminal screen used by live panes.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::Snapshot;
use dawsha_terminal::screen::Screen;
use serde_json::Value;
use std::time::Instant;

#[derive(Debug, Clone)]
struct Event {
    at_ms: f64,
    data: EventData,
}

#[derive(Debug, Clone)]
enum EventData {
    Output(String),
    Resize(u16, u16),
}

/// The window's current replay position and terminal screen.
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
    /// Total recorded time in milliseconds.
    pub total_ms: f64,
    events: Vec<Event>,
    next_event: usize,
    screen: Screen,
    last_tick: Instant,
}

impl Replay {
    /// Parses asciicast v2 text and creates a paused replay at the start.
    pub fn parse(id: String, title: String, agent: String, cast: &str) -> Result<Self, String> {
        let mut lines = cast.lines();
        let header = lines
            .next()
            .ok_or_else(|| "This recording has no terminal header.".to_string())?;
        let header: Value = serde_json::from_str(header)
            .map_err(|_| "This recording has an invalid terminal header.".to_string())?;
        let dimension = |name: &str, fallback: u16| match header
            .get(name)
            .and_then(Value::as_u64)
            .and_then(|value| u16::try_from(value).ok())
        {
            Some(value) if value > 0 => value,
            _ => fallback,
        };
        let mut events = Vec::new();
        let mut total_ms = 0.0_f64;
        for line in lines {
            let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(at_ms) = parts.first().and_then(Value::as_f64) else {
                continue;
            };
            let Some(kind) = parts.get(1).and_then(Value::as_str) else {
                continue;
            };
            let Some(data) = parts.get(2).and_then(Value::as_str) else {
                continue;
            };
            let bounded = at_ms.max(0.0) * 1000.0;
            total_ms = total_ms.max(bounded);
            let event = match kind {
                "o" => Some(EventData::Output(data.to_string())),
                "r" => parse_resize(data).map(|(cols, rows)| EventData::Resize(cols, rows)),
                _ => None,
            };
            if let Some(data) = event {
                events.push(Event {
                    at_ms: bounded,
                    data,
                });
            }
        }
        Ok(Self {
            id,
            title,
            agent,
            playing: false,
            position_ms: 0.0,
            total_ms,
            events,
            next_event: 0,
            screen: Screen::new(dimension("width", 80), dimension("height", 24)),
            last_tick: Instant::now(),
        })
    }

    /// Starts or pauses playback, rebasing the clock so paused time is not counted.
    pub fn set_playing(&mut self, playing: bool, now: Instant) {
        self.last_tick = now;
        self.playing = playing;
    }

    /// Advances visible terminal output up to `now` and stops when the recording ends.
    pub fn advance(&mut self, now: Instant) {
        if self.playing {
            let elapsed = now.duration_since(self.last_tick).as_secs_f64() * 1000.0;
            self.position_ms = (self.position_ms + elapsed).min(self.total_ms);
            while let Some(event) = self.events.get(self.next_event) {
                if event.at_ms > self.position_ms {
                    break;
                }
                match &event.data {
                    EventData::Output(text) => self.screen.feed(text.as_bytes()),
                    EventData::Resize(cols, rows) => self.screen.resize(*cols, *rows),
                }
                self.next_event += 1;
            }
            if self.position_ms >= self.total_ms {
                self.playing = false;
            }
        }
        self.last_tick = now;
    }

    /// The visible screen at the current playback position.
    pub fn snapshot(&self) -> Snapshot {
        let seq = u64::try_from(self.next_event).unwrap_or(u64::MAX);
        self.screen.snapshot(SessionId(1), 1, seq)
    }
}

fn parse_resize(text: &str) -> Option<(u16, u16)> {
    let (cols, rows) = text.split_once('x')?;
    let cols = cols.parse::<u16>().ok()?;
    let rows = rows.parse::<u16>().ok()?;
    (cols > 0 && rows > 0).then_some((cols, rows))
}
