//! The shape on disk: Electron's names, one entry at a time.

use super::{Agent, Automation, Entry, RunRecord, Schedule, Task, TaskState};
use super::{CONCURRENCY_DEFAULT, CONCURRENCY_MAX, UNREAD_WARNING};
use crate::automation::schedules::MAX_RUN_RECORDS;
use serde_json::{json, Map, Value};

const SCHEDULES: &str = "scheduledRuns";
const QUEUE: &str = "queuedPrompts";

fn text(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_string)
}

fn number(map: &Map<String, Value>, key: &str) -> Option<i64> {
    let value = map.get(key)?;
    value.as_i64().or_else(|| value.as_f64().map(|n| n as i64))
}

fn clipped(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn read_record(value: &Value) -> Option<RunRecord> {
    let map = value.as_object()?;
    Some(RunRecord {
        at: number(map, "at")?,
        failed: map.get("status").and_then(Value::as_str) == Some("failed"),
        pane: text(map, "paneId"),
        error: text(map, "error"),
    })
}

fn read_schedule(value: &Value) -> Option<Schedule> {
    let map = value.as_object()?;
    let prompt = clipped(text(map, "prompt")?.trim(), 20_000);
    let name = clipped(text(map, "name")?.trim(), 120);
    let days: Vec<u8> = map
        .get("days")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter(|day| *day <= 6)
        .map(|day| day as u8)
        .collect();
    let once_at = number(map, "onceAt");
    let clock = |key: &str, max: i64| number(map, key).map(|n| n.clamp(0, max) as u8);
    let (hour, minute) = (clock("hour", 23), clock("minute", 59));
    if prompt.is_empty() || name.is_empty() {
        return None;
    }
    if once_at.is_none() && (days.is_empty() || hour.is_none() || minute.is_none()) {
        return None;
    }
    Some(Schedule {
        id: text(map, "id")?,
        name,
        project: text(map, "projectId")?,
        agent: Agent::from_id(map.get("agent")?.as_str()?)?,
        prompt,
        days,
        hour: hour.unwrap_or(0),
        minute: minute.unwrap_or(0),
        once_at,
        worktree: map.get("worktree") != Some(&Value::Bool(false)),
        enabled: map.get("enabled") != Some(&Value::Bool(false)),
        last_run_at: number(map, "lastRunAt"),
        last_checked_at: number(map, "lastCheckedAt"),
        runs: map
            .get("runs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(read_record)
            .take(MAX_RUN_RECORDS)
            .collect(),
        extra: map.clone(),
    })
}

fn read_task(value: &Value) -> Option<Task> {
    let map = value.as_object()?;
    // A state this version does not know is not guessed: guessing "queued" would run the prompt again.
    let state = match map.get("state") {
        None => TaskState::Queued,
        Some(value) => match value.as_str()? {
            "queued" => TaskState::Queued,
            "running" => TaskState::Running,
            "done" => TaskState::Done,
            "failed" => TaskState::Failed,
            _ => return None,
        },
    };
    Some(Task {
        id: text(map, "id")?,
        project: text(map, "projectId")?,
        name: clipped(&text(map, "name").unwrap_or_else(|| "Task".into()), 120),
        prompt: clipped(&text(map, "prompt")?, 20_000),
        agent: text(map, "agent").and_then(|id| Agent::from_id(&id)),
        state,
        pane: text(map, "paneId"),
        error: text(map, "error").map(|e| clipped(&e, 300)),
        created_at: number(map, "createdAt").unwrap_or(0),
        extra: map.clone(),
    })
}

fn set(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            map.insert(key.to_string(), value);
        }
        None => {
            map.remove(key);
        }
    }
}

fn schedule_value(s: &Schedule) -> Value {
    let mut map = s.extra.clone();
    let runs: Vec<Value> = s
        .runs
        .iter()
        .map(|run| {
            let mut out = Map::new();
            out.insert("at".into(), json!(run.at));
            out.insert(
                "status".into(),
                json!(if run.failed { "failed" } else { "started" }),
            );
            set(&mut out, "paneId", run.pane.as_ref().map(|p| json!(p)));
            set(&mut out, "error", run.error.as_ref().map(|e| json!(e)));
            Value::Object(out)
        })
        .collect();
    for (key, value) in [
        ("id", json!(s.id)),
        ("name", json!(s.name)),
        ("projectId", json!(s.project)),
        ("agent", json!(s.agent.id())),
        ("prompt", json!(s.prompt)),
        ("days", json!(s.days)),
        ("hour", json!(s.hour)),
        ("minute", json!(s.minute)),
        ("worktree", json!(s.worktree)),
        ("runs", Value::Array(runs)),
    ] {
        map.insert(key.to_string(), value);
    }
    set(&mut map, "onceAt", s.once_at.map(|n| json!(n)));
    set(&mut map, "lastRunAt", s.last_run_at.map(|n| json!(n)));
    set(
        &mut map,
        "lastCheckedAt",
        s.last_checked_at.map(|n| json!(n)),
    );
    set(&mut map, "enabled", (!s.enabled).then(|| json!(false)));
    Value::Object(map)
}

fn task_value(t: &Task) -> Value {
    let mut map = t.extra.clone();
    for (key, value) in [
        ("id", json!(t.id)),
        ("projectId", json!(t.project)),
        ("name", json!(t.name)),
        ("prompt", json!(t.prompt)),
        ("state", json!(t.state.id())),
        ("createdAt", json!(t.created_at)),
    ] {
        map.insert(key.to_string(), value);
    }
    set(&mut map, "agent", t.agent.map(|a| json!(a.id())));
    set(&mut map, "paneId", t.pane.as_ref().map(|p| json!(p)));
    set(&mut map, "error", t.error.as_ref().map(|e| json!(e)));
    Value::Object(map)
}

type Read<T> = (Vec<Entry<T>>, Option<Value>);

fn read_list<T>(
    obj: &Map<String, Value>,
    key: &str,
    what: &str,
    read: fn(&Value) -> Option<T>,
    warnings: &mut Vec<String>,
) -> Read<T> {
    let mut broken = obj.get(&format!("{key}Unread")).cloned();
    let entries: Vec<Entry<T>> = match obj.get(key) {
        None => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| read(item).map_or_else(|| Entry::Unread(item.clone()), Entry::Read))
            .collect(),
        Some(other) => {
            broken = Some(other.clone());
            Vec::new()
        }
    };
    let unread = entries
        .iter()
        .filter(|e| matches!(e, Entry::Unread(_)))
        .count();
    if unread > 0 {
        warnings.push(format!("{unread} of the {what} {UNREAD_WARNING}"));
    }
    if broken.is_some() {
        warnings.push(format!("The list of {what} {UNREAD_WARNING}"));
    }
    (entries, broken)
}

fn write_list<T>(
    obj: &mut Map<String, Value>,
    key: &str,
    entries: &[Entry<T>],
    broken: Option<&Value>,
    value: fn(&T) -> Value,
) {
    let items = entries
        .iter()
        .map(|entry| match entry {
            Entry::Read(item) => value(item),
            Entry::Unread(raw) => raw.clone(),
        })
        .collect();
    obj.insert(key.to_string(), Value::Array(items));
    if let Some(broken) = broken {
        obj.insert(format!("{key}Unread"), broken.clone());
    }
}

impl Automation {
    pub fn parse(obj: &Map<String, Value>, warnings: &mut Vec<String>) -> Self {
        let (schedules, broken_schedules) =
            read_list(obj, SCHEDULES, "scheduled runs", read_schedule, warnings);
        let (queue, broken_queue) = read_list(obj, QUEUE, "queued prompts", read_task, warnings);
        let concurrency = obj
            .get("queueConcurrency")
            .and_then(Value::as_f64)
            .map_or(CONCURRENCY_DEFAULT, |n| {
                (n.floor() as i64).clamp(1, CONCURRENCY_MAX.into()) as u32
            });
        let agent = obj
            .get("queueAgent")
            .and_then(Value::as_str)
            .and_then(Agent::from_id)
            .unwrap_or_default();
        Self {
            schedules,
            queue,
            concurrency,
            agent,
            broken_schedules,
            broken_queue,
        }
    }

    pub fn write(&self, obj: &mut Map<String, Value>) {
        write_list(
            obj,
            SCHEDULES,
            &self.schedules,
            self.broken_schedules.as_ref(),
            schedule_value,
        );
        write_list(
            obj,
            QUEUE,
            &self.queue,
            self.broken_queue.as_ref(),
            task_value,
        );
        obj.insert("queueConcurrency".into(), json!(self.concurrency));
        obj.insert("queueAgent".into(), json!(self.agent.id()));
    }
}
