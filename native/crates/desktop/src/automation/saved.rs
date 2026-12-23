//! Schedules and queued prompts under Dawsha 1's names and shapes. An entry that cannot be read is
//! kept as it was and written back; a list that cannot be read is kept under a second key.

mod file;

use super::schedules::MAX_RUN_RECORDS;
use serde_json::{Map, Value};

/// Ends every warning about entries that could not be read.
pub const UNREAD_WARNING: &str = "could not be read and is left in the file";
const CONCURRENCY_DEFAULT: u32 = 2;
const CONCURRENCY_MAX: u32 = 10;

/// The agents a schedule or a queued prompt may start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Agent {
    #[default]
    Claude,
    Codex,
}

impl Agent {
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }
}

/// One start of a schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    pub at: i64,
    pub failed: bool,
    pub pane: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub project: String,
    pub agent: Agent,
    pub prompt: String,
    /// 0 is Sunday.
    pub days: Vec<u8>,
    pub hour: u8,
    pub minute: u8,
    pub once_at: Option<i64>,
    pub worktree: bool,
    pub enabled: bool,
    pub last_run_at: Option<i64>,
    pub last_checked_at: Option<i64>,
    /// Newest first.
    pub runs: Vec<RunRecord>,
    /// The object as it was read, so keys this version does not know are kept.
    pub extra: Map<String, Value>,
}

impl Schedule {
    /// Adds a run at the front and keeps the newest ones.
    pub fn record(&mut self, record: RunRecord) {
        self.last_run_at = Some(record.at);
        self.runs.insert(0, record);
        self.runs.truncate(MAX_RUN_RECORDS);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Queued,
    Running,
    Done,
    Failed,
}

impl TaskState {
    fn id(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub project: String,
    pub name: String,
    pub prompt: String,
    pub agent: Option<Agent>,
    pub state: TaskState,
    pub pane: Option<String>,
    pub error: Option<String>,
    pub created_at: i64,
    pub extra: Map<String, Value>,
}

/// A saved entry: understood, or kept exactly as found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry<T> {
    Read(T),
    Unread(Value),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automation {
    schedules: Vec<Entry<Schedule>>,
    queue: Vec<Entry<Task>>,
    pub concurrency: u32,
    pub agent: Agent,
    broken_schedules: Option<Value>,
    broken_queue: Option<Value>,
}

impl Default for Automation {
    fn default() -> Self {
        Self {
            schedules: Vec::new(),
            queue: Vec::new(),
            concurrency: CONCURRENCY_DEFAULT,
            agent: Agent::Claude,
            broken_schedules: None,
            broken_queue: None,
        }
    }
}

impl Automation {
    /// How many entries are only kept, not used.
    pub fn unread(&self) -> usize {
        let schedules = self
            .schedules
            .iter()
            .filter(|e| matches!(e, Entry::Unread(_)))
            .count();
        let queue = self
            .queue
            .iter()
            .filter(|e| matches!(e, Entry::Unread(_)))
            .count();
        schedules
            + queue
            + usize::from(self.broken_schedules.is_some())
            + usize::from(self.broken_queue.is_some())
    }

    pub fn schedules(&self) -> impl Iterator<Item = &Schedule> {
        self.schedules.iter().filter_map(|e| match e {
            Entry::Read(s) => Some(s),
            Entry::Unread(_) => None,
        })
    }

    pub fn schedules_mut(&mut self) -> impl Iterator<Item = &mut Schedule> {
        self.schedules.iter_mut().filter_map(|e| match e {
            Entry::Read(s) => Some(s),
            Entry::Unread(_) => None,
        })
    }

    pub fn schedule(&self, id: &str) -> Option<&Schedule> {
        self.schedules().find(|s| s.id == id)
    }

    /// Replaces the schedule with the same id, or adds it at the end.
    pub fn put_schedule(&mut self, schedule: Schedule) {
        if self.schedule(&schedule.id).is_none() {
            self.schedules.push(Entry::Read(schedule));
        } else if let Some(held) = self.schedules_mut().find(|s| s.id == schedule.id) {
            *held = schedule;
        }
    }

    pub fn remove_schedule(&mut self, id: &str) {
        self.schedules
            .retain(|e| !matches!(e, Entry::Read(s) if s.id == id));
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.queue.iter().filter_map(|e| match e {
            Entry::Read(t) => Some(t),
            Entry::Unread(_) => None,
        })
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks().find(|t| t.id == id)
    }

    pub fn task_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.queue.iter_mut().find_map(|e| match e {
            Entry::Read(t) if t.id == id => Some(t),
            _ => None,
        })
    }

    pub fn push_task(&mut self, task: Task) {
        self.queue.push(Entry::Read(task));
    }

    pub fn remove_task(&mut self, id: &str) {
        self.queue
            .retain(|e| !matches!(e, Entry::Read(t) if t.id == id));
    }

    /// Moves a task one place up or down among the tasks of its own project.
    pub fn move_task(&mut self, id: &str, up: bool) {
        let Some(project) = self.task(id).map(|t| t.project.clone()) else {
            return;
        };
        let places: Vec<(usize, bool)> = self
            .queue
            .iter()
            .enumerate()
            .filter_map(|(at, e)| match e {
                Entry::Read(t) if t.project == project => Some((at, t.id == id)),
                _ => None,
            })
            .collect();
        let Some(from) = places.iter().position(|(_, this)| *this) else {
            return;
        };
        let to = if up {
            from.checked_sub(1)
        } else {
            Some(from + 1)
        };
        if let Some(&(other, _)) = to.and_then(|to| places.get(to)) {
            self.queue.swap(places[from].0, other);
        }
    }
}
