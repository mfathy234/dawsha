//! The mission store: one SQLite file holding every mission, its event history, reservations, checkpoints and exhausted providers.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};

use crate::limits::truncate_utf16;
use crate::model::{impacted, validate_plan, MissionTask, Plan, VerifyStatus};
use crate::state::{Mission, MissionStatus, Progress, TaskState};
use crate::view::{Event, MissionView, TaskView};

/// A checkpoint row: the revision that recorded it, the task, and the commit it points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointRow {
    pub revision: i64,
    pub task: String,
    pub sha: String,
}

const SCHEMA: &str = "
  CREATE TABLE IF NOT EXISTS missions(id TEXT PRIMARY KEY, body TEXT NOT NULL);
  CREATE TABLE IF NOT EXISTS events(mission TEXT, revision INTEGER, at INTEGER, action TEXT, PRIMARY KEY(mission, revision));
  CREATE TABLE IF NOT EXISTS reservations(token TEXT PRIMARY KEY, provider TEXT, quota INTEGER, released INTEGER);
  CREATE TABLE IF NOT EXISTS checkpoints(mission TEXT, revision INTEGER, task TEXT, sha TEXT, PRIMARY KEY(mission,revision));
  CREATE TABLE IF NOT EXISTS exhausted(provider TEXT PRIMARY KEY, at INTEGER);
";

pub(crate) fn db(error: rusqlite::Error) -> String {
    format!("Mission storage failed: {error}")
}

/// Milliseconds since the Unix epoch, as the events table records them.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// True for a full git object id (SHA-1 or SHA-256), lowercase hex.
pub fn is_object_id(text: &str) -> bool {
    (text.len() == 40 || text.len() == 64)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Reads one mission inside a transaction or on the connection.
pub(crate) fn read_mission(conn: &Connection, id: &str) -> Result<Mission, String> {
    let body: Option<String> = conn
        .query_row(
            "SELECT body FROM missions WHERE id=?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(db)?;
    let body = body.ok_or_else(|| "Unknown mission.".to_string())?;
    serde_json::from_str(&body).map_err(|e| format!("Stored mission is unreadable: {e}"))
}

/// The mission store. Every change runs in one immediate transaction, so concurrent writers see each other's changes in order.
pub struct MissionStore {
    pub(crate) conn: Connection,
}

impl MissionStore {
    /// Opens (or creates) the store file.
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(db)?;
        Self::setup(conn)
    }

    /// A store that lives only in memory; for tests.
    pub fn open_in_memory() -> Result<Self, String> {
        Self::setup(Connection::open_in_memory().map_err(db)?)
    }

    fn setup(conn: Connection) -> Result<Self, String> {
        conn.busy_timeout(Duration::from_secs(3)).map_err(db)?;
        conn.execute_batch(SCHEMA).map_err(db)?;
        Ok(MissionStore { conn })
    }

    /// Every mission, newest first. `live` names the claim tokens that a running engine still holds; other claims are orphaned.
    pub fn list(
        &self,
        live: &std::collections::HashSet<String>,
    ) -> Result<Vec<MissionView>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT body FROM missions ORDER BY rowid DESC")
            .map_err(db)?;
        let bodies: Vec<String> = stmt
            .query_map([], |row| row.get(0))
            .map_err(db)?
            .collect::<Result<_, _>>()
            .map_err(db)?;
        bodies
            .iter()
            .map(|body| {
                let m: Mission = serde_json::from_str(body)
                    .map_err(|e| format!("Stored mission is unreadable: {e}"))?;
                let events = self.events(&m.id)?;
                let tasks = m.progress.iter().map(|p| task_view(p, live)).collect();
                Ok(MissionView {
                    id: m.id,
                    revision: m.revision,
                    status: status_word(m.status),
                    plan: m.plan,
                    tasks,
                    waiting: None,
                    events,
                })
            })
            .collect()
    }

    fn events(&self, id: &str) -> Result<Vec<Event>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT at,action FROM events WHERE mission=?1 ORDER BY revision DESC LIMIT 100",
            )
            .map_err(db)?;
        let rows = stmt
            .query_map(params![id], |row| {
                Ok(Event {
                    at: row.get(0)?,
                    action: row.get(1)?,
                })
            })
            .map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    /// One mission as stored.
    pub fn read(&self, id: &str) -> Result<Mission, String> {
        read_mission(&self.conn, id)
    }

    /// Applies an edit inside one immediate transaction. The edit returns the event text to record, or `None` to change nothing.
    pub(crate) fn change<F>(&mut self, id: &str, edit: F) -> Result<(), String>
    where
        F: FnOnce(&Transaction<'_>, &mut Mission) -> Result<Option<String>, String>,
    {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let mut m = read_mission(&tx, id)?;
        if let Some(event) = edit(&tx, &mut m)? {
            m.revision += 1;
            let body = serde_json::to_string(&m).map_err(|e| e.to_string())?;
            tx.execute("UPDATE missions SET body=?1 WHERE id=?2", params![body, id])
                .map_err(db)?;
            tx.execute(
                "INSERT INTO events VALUES (?1,?2,?3,?4)",
                params![id, m.revision, now_ms(), event],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    /// Stores a new draft mission. Nothing runs until it is approved.
    pub fn create(&mut self, plan: Plan) -> Result<String, String> {
        validate_plan(&plan)?;
        let mission = Mission {
            id: uuid::Uuid::new_v4().to_string(),
            revision: 0,
            status: MissionStatus::Draft,
            progress: plan.tasks.iter().map(|t| Progress::queued(&t.id)).collect(),
            plan,
        };
        let body = serde_json::to_string(&mission).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO missions VALUES (?1,?2)",
                params![mission.id, body],
            )
            .map_err(db)?;
        Ok(mission.id)
    }

    pub fn pause(&mut self, id: &str) -> Result<(), String> {
        self.change(id, |_, m| {
            if m.status != MissionStatus::Running {
                return Err("Mission is not running.".into());
            }
            m.status = MissionStatus::Paused;
            Ok(Some("Paused".into()))
        })
    }

    pub fn resume(&mut self, id: &str) -> Result<(), String> {
        self.change(id, |_, m| {
            if m.status != MissionStatus::Paused
                || m.progress.iter().any(|p| p.state == TaskState::Failed)
            {
                return Err("Resolve failed tasks before resuming.".into());
            }
            m.status = MissionStatus::Running;
            Ok(Some("Resumed".into()))
        })
    }

    /// Ends a mission for good, a draft too. Every claim is dropped, so a late result of a stopped worker finds no
    /// owner and changes nothing. Returns the tokens of the dropped claims, for stopping their workers.
    pub fn abort(&mut self, id: &str, now: i64) -> Result<Vec<String>, String> {
        let mut tokens = Vec::new();
        self.change(id, |tx, m| {
            let open = [
                MissionStatus::Draft,
                MissionStatus::Running,
                MissionStatus::Paused,
            ];
            if !open.contains(&m.status) {
                return Err("This mission has already ended.".into());
            }
            for p in &mut m.progress {
                p.next = None;
                if p.verify_status == Some(VerifyStatus::Pending) {
                    p.verify_status = None;
                    p.verify_output = None;
                }
                let Some(claim) = p.claim.take() else {
                    continue;
                };
                tx.execute(
                    "UPDATE reservations SET released=?1 WHERE token=?2",
                    params![now, claim.token],
                )
                .map_err(db)?;
                tokens.push(claim.token);
            }
            m.status = MissionStatus::Aborted;
            Ok(Some("Aborted".into()))
        })?;
        Ok(tokens)
    }

    /// Records the commit a worker produced for its claimed task.
    pub fn checkpoint(&mut self, id: &str, token: &str, sha: &str) -> Result<(), String> {
        if !is_object_id(sha) {
            return Err("Invalid checkpoint.".into());
        }
        self.change(id, |tx, m| {
            let revision = m.revision + 1;
            let owner = m.owner_mut(token).ok_or("Stale task owner.")?;
            owner.checkpoint = Some(sha.to_string());
            let task = owner.id.clone();
            tx.execute(
                "INSERT INTO checkpoints VALUES (?1,?2,?3,?4)",
                params![id, revision, task, sha],
            )
            .map_err(db)?;
            Ok(Some(format!("Checkpoint for {task}")))
        })
    }

    /// Records the verification gate's result. A failed gate becomes the next worker's feedback.
    pub fn verification(
        &mut self,
        id: &str,
        token: &str,
        status: VerifyStatus,
        output: &str,
    ) -> Result<(), String> {
        self.change(id, |_, m| {
            let owner = m.owner_mut(token).ok_or("Stale task owner.")?;
            owner.verify_status = Some(status);
            owner.verify_output = Some(truncate_utf16(output, 16_384).to_string());
            if status == VerifyStatus::Failed {
                let text = format!("The verification command failed on your last checkpoint. Fix the files so it passes.\n{output}");
                owner.feedback = Some(truncate_utf16(&text, 4000).to_string());
            }
            let id = owner.id.clone();
            Ok(Some(if status == VerifyStatus::Pending {
                format!("Verification started for {id}")
            } else {
                format!("Verification {} for {id}", verify_word(status))
            }))
        })
    }

    /// Marks a task's branch as merged into the project checkout.
    pub fn merged(&mut self, id: &str, task_id: &str, now: i64) -> Result<(), String> {
        self.change(id, |_, m| {
            let p = m.progress.iter_mut().find(|row| row.id == task_id);
            match p {
                Some(p) if p.state == TaskState::Done && p.branch.is_some() => {
                    p.merged_at = Some(now);
                    Ok(Some(format!("Merged {task_id} into the project checkout")))
                }
                _ => Err("Only a finished task with a branch can be merged.".into()),
            }
        })
    }

    /// Every checkpoint recorded for a mission, in revision order.
    pub fn checkpoints(&self, id: &str) -> Result<Vec<CheckpointRow>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT revision,task,sha FROM checkpoints WHERE mission=?1 ORDER BY revision")
            .map_err(db)?;
        let rows = stmt
            .query_map(params![id], |row| {
                Ok(CheckpointRow {
                    revision: row.get(0)?,
                    task: row.get(1)?,
                    sha: row.get(2)?,
                })
            })
            .map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    /// Replaces the plan. Tasks that changed, and everything downstream of them, start again; the rest keep their evidence.
    pub fn replan(&mut self, id: &str, revision: i64, plan: Plan) -> Result<(), String> {
        validate_plan(&plan)?;
        self.change(id, |_, m| {
            if m.status == MissionStatus::Aborted {
                return Err("This mission was aborted.".into());
            }
            if m.revision != revision
                || m.status == MissionStatus::Running
                || m.progress.iter().any(|p| p.claim.is_some())
            {
                return Err("Pause and finish active work, then reload the mission.".into());
            }
            let reset = changed_reset(m, &plan);
            m.progress = plan
                .tasks
                .iter()
                .map(|t| match m.progress.iter().find(|p| p.id == t.id) {
                    Some(old) if !reset.contains(&t.id) => Progress {
                        next: None,
                        ..old.clone()
                    },
                    _ => Progress::queued(&t.id),
                })
                .collect();
            m.plan = plan.clone();
            m.status = MissionStatus::Draft;
            Ok(Some(
                "Replanned. Review the new scope before approval.".into(),
            ))
        })
    }

    /// Asks that a task go to another approved worker.
    pub fn handoff(&mut self, id: &str, task_id: &str, worker_id: &str) -> Result<(), String> {
        self.change(id, |_, m| {
            let m_status = m.status;
            let approved = m.plan.workers.iter().any(|w| w.id == worker_id);
            let p = m.progress.iter_mut().find(|row| row.id == task_id);
            let Some(p) = p.filter(|p| {
                p.claim.is_none()
                    && p.state != TaskState::Done
                    && approved
                    && !matches!(m_status, MissionStatus::Draft | MissionStatus::Aborted)
            }) else {
                return Err("Choose an idle task and approved worker.".into());
            };
            if p.state == TaskState::Review && p.author.as_ref().is_some_and(|a| a.id == worker_id)
            {
                return Err("Choose an independent reviewer.".into());
            }
            if p.state == TaskState::Failed {
                p.state = TaskState::Queued;
                p.attempts = 0;
            }
            p.next = Some(worker_id.to_string());
            Ok(Some(format!(
                "Handoff approved for {task_id} to {worker_id}"
            )))
        })
    }

    /// Gives a failed task another round of attempts.
    pub fn retry(&mut self, id: &str, task_id: &str) -> Result<(), String> {
        self.change(id, |_, m| {
            if m.status == MissionStatus::Aborted {
                return Err("This mission was aborted.".into());
            }
            let p = m.progress.iter_mut().find(|row| row.id == task_id);
            match p {
                Some(p) if p.claim.is_none() && p.state == TaskState::Failed => {
                    p.state = TaskState::Queued;
                    p.attempts = 0;
                    Ok(Some(format!("Retry approved for {task_id}")))
                }
                _ => Err("Choose a failed task.".into()),
            }
        })
    }

    /// Approves a draft at the revision the person reviewed.
    pub fn approve(&mut self, id: &str, revision: i64) -> Result<(), String> {
        self.change(id, |_, m| {
            if m.status != MissionStatus::Draft || m.revision != revision {
                return Err("Approval expired.".into());
            }
            validate_plan(&m.plan)?;
            m.status = if m.progress.iter().all(|p| p.state == TaskState::Done) {
                MissionStatus::Complete
            } else if m.progress.iter().any(|p| p.state == TaskState::Failed) {
                MissionStatus::Paused
            } else {
                MissionStatus::Running
            };
            Ok(Some("Approved".into()))
        })
    }
}

/// The ids of tasks whose planning inputs changed, plus everything that depends on them.
fn changed_reset(m: &Mission, plan: &Plan) -> std::collections::BTreeSet<String> {
    let changed: Vec<String> = plan
        .tasks
        .iter()
        .filter(|task| {
            let old = m.plan.tasks.iter().find(|t| t.id == task.id);
            plan.constraints != m.plan.constraints
                || base_of(plan, &task.repo) != base_of(&m.plan, &task.repo)
                || old.map(task_json) != Some(task_json(task))
        })
        .map(|t| t.id.clone())
        .collect();
    impacted(&plan.tasks, &changed).into_iter().collect()
}

fn task_json(task: &MissionTask) -> String {
    serde_json::to_string(task).unwrap_or_default()
}

fn base_of(plan: &Plan, repo: &str) -> Option<String> {
    plan.bases.as_ref().and_then(|b| b.get(repo)).cloned()
}

fn status_word(status: MissionStatus) -> String {
    match status {
        MissionStatus::Draft => "draft",
        MissionStatus::Running => "running",
        MissionStatus::Paused => "paused",
        MissionStatus::Complete => "complete",
        MissionStatus::Aborted => "aborted",
    }
    .into()
}

pub(crate) fn verify_word(status: VerifyStatus) -> &'static str {
    match status {
        VerifyStatus::Pending => "pending",
        VerifyStatus::Passed => "passed",
        VerifyStatus::Failed => "failed",
        VerifyStatus::Error => "error",
    }
}

fn task_view(p: &Progress, live: &std::collections::HashSet<String>) -> TaskView {
    let state = match &p.claim {
        Some(claim) => match claim.phase {
            crate::state::Phase::Work => "work",
            crate::state::Phase::Review => "review",
        }
        .to_string(),
        None => state_word(p.state),
    };
    TaskView {
        state,
        attempts: p.attempts,
        active: p.claim.is_some(),
        orphaned: p.claim.as_ref().is_some_and(|c| !live.contains(&c.token)),
        worker: p
            .claim
            .as_ref()
            .map(|c| c.worker.id.clone())
            .or_else(|| p.next.clone())
            .or_else(|| p.previous.clone()),
        checkpoint: p.checkpoint.clone(),
        branch: p.branch.clone(),
        summary: p.summary.clone(),
        verify_status: p.verify_status,
        verify_output: p.verify_output.clone(),
        merged_at: p.merged_at,
    }
}

fn state_word(state: TaskState) -> String {
    match state {
        TaskState::Queued => "queued",
        TaskState::Review => "review",
        TaskState::Done => "done",
        TaskState::Failed => "failed",
    }
    .into()
}
