//! Handing tasks to workers: claiming the next task that may start, finishing or recovering a claim, and the quota check that gates each start.

use rusqlite::{params, OptionalExtension, Transaction};
use uuid::Uuid;

use crate::limits::truncate_utf16;
use crate::model::{overlaps, Autonomy, MissionTask, Worker};
use crate::quota::{provider_limits, LimitState, LimitStore};
use crate::state::{Claim, Mission, MissionStatus, Phase, TaskState};
use crate::store::{db, MissionStore};

/// How a claimed attempt ended. `Interrupted` is written by recovery, not by a worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    Quota,
    Unavailable,
    Interrupted,
}

impl Outcome {
    fn word(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::Failed => "failed",
            Outcome::Quota => "quota",
            Outcome::Unavailable => "unavailable",
            Outcome::Interrupted => "interrupted",
        }
    }
}

fn phase_word(phase: Phase) -> &'static str {
    match phase {
        Phase::Work => "work",
        Phase::Review => "review",
    }
}

/// Whether a worker's provider has room for this task now: a fresh reading, no exhaustion since it was taken, and every window under the cap with the reserve and reservations counted.
fn available(
    tx: &Transaction<'_>,
    worker: &Worker,
    task: &MissionTask,
    reserve: i64,
    limits: &LimitStore,
    now: i64,
) -> Result<bool, String> {
    let reading = provider_limits(limits, &worker.provider, now);
    let Some(at) = reading.at else {
        return Ok(false);
    };
    if reading.state != LimitState::Fresh || reading.windows.is_empty() || at > now {
        return Ok(false);
    }
    let exhausted: Option<i64> = tx
        .query_row(
            "SELECT at FROM exhausted WHERE provider=?1",
            params![worker.provider],
            |row| row.get(0),
        )
        .optional()
        .map_err(db)?;
    if exhausted.is_some_and(|e| e >= at) {
        return Ok(false);
    }
    let reserved: Option<i64> = tx
        .query_row(
            "SELECT SUM(quota) FROM reservations WHERE provider=?1 AND (released IS NULL OR released>=?2)",
            params![worker.provider, at],
            |row| row.get(0),
        )
        .map_err(db)?;
    let required = (reserve + task.quota + reserved.unwrap_or(0)) as f64;
    Ok(reading.windows.iter().all(|w| {
        w.percent.is_finite()
            && w.percent >= 0.0
            && w.percent + required <= 100.0
            && w.resets_at.is_none_or(|r| r > now)
    }))
}

/// Every claim held by any mission, and every task that holds a claim or waits for review, across the whole store.
fn held_across(tx: &Transaction<'_>) -> Result<(Vec<Claim>, Vec<MissionTask>), String> {
    let mut stmt = tx.prepare("SELECT body FROM missions").map_err(db)?;
    let bodies: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .map_err(db)?
        .collect::<Result<_, _>>()
        .map_err(db)?;
    let (mut active, mut held) = (Vec::new(), Vec::new());
    for body in bodies {
        let other: Mission = serde_json::from_str(&body)
            .map_err(|e| format!("Stored mission is unreadable: {e}"))?;
        for (i, p) in other.progress.iter().enumerate() {
            if let Some(claim) = &p.claim {
                active.push(claim.clone());
            }
            if p.claim.is_some() || p.state == TaskState::Review {
                if let Some(task) = other.plan.tasks.get(i) {
                    held.push(task.clone());
                }
            }
        }
    }
    Ok((active, held))
}

fn provider_of(m: &Mission, index: usize) -> String {
    let author = m.progress[index]
        .author
        .as_ref()
        .map(|a| a.provider.as_str());
    m.plan
        .workers
        .iter()
        .find(|w| Some(w.provider.as_str()) == author)
        .map(|w| w.provider.clone())
        .or_else(|| m.plan.workers.first().map(|w| w.provider.clone()))
        .unwrap_or_default()
}

struct Pool<'a> {
    active: &'a [Claim],
    limits: &'a LimitStore,
    now: i64,
}

fn eligible_worker(
    tx: &Transaction<'_>,
    m: &Mission,
    index: usize,
    phase: Phase,
    pool: &Pool,
    may: &dyn Fn(&Worker, &MissionTask, Phase) -> bool,
) -> Result<Option<Worker>, String> {
    let p = &m.progress[index];
    let task = &m.plan.tasks[index];
    let provider = provider_of(m, index);
    let allow_switch = m.plan.allow_switch.unwrap_or(false);
    for w in &m.plan.workers {
        let picked = match &p.next {
            Some(next) => w.id == *next,
            None => w.provider == provider || allow_switch,
        };
        let fresh_reviewer = phase != Phase::Review
            || p.author.as_ref().map(|a| a.id.as_str()) != Some(w.id.as_str());
        let idle = !pool.active.iter().any(|c| c.worker.id == w.id);
        if picked
            && fresh_reviewer
            && idle
            && may(w, task, phase)
            && available(tx, w, task, m.plan.reserve, pool.limits, pool.now)?
        {
            return Ok(Some(w.clone()));
        }
    }
    Ok(None)
}

impl MissionStore {
    /// Claims the next task of a running mission that may start: review before work, dependencies done, no overlapping path held, a worker free and quota available.
    pub fn claim(
        &mut self,
        id: &str,
        limits: &LimitStore,
        now: i64,
        may: &dyn Fn(&Worker, &MissionTask, Phase) -> bool,
    ) -> Result<Option<Claim>, String> {
        let mut result = None;
        self.change(id, |tx, m| {
            if m.status != MissionStatus::Running
                || i64::try_from(m.progress.iter().filter(|p| p.claim.is_some()).count())
                    .unwrap_or(i64::MAX)
                    >= m.plan.parallel
            {
                return Ok(None);
            }
            let (active, held) = held_across(tx)?;
            let done: Vec<String> = m
                .progress
                .iter()
                .filter(|p| p.state == TaskState::Done)
                .map(|p| p.id.clone())
                .collect();
            for phase in [Phase::Review, Phase::Work] {
                let wanted = if phase == Phase::Review {
                    TaskState::Review
                } else {
                    TaskState::Queued
                };
                for i in 0..m.progress.len() {
                    let p = &m.progress[i];
                    let task = m.plan.tasks[i].clone();
                    if p.claim.is_some()
                        || p.state != wanted
                        || !task.needs.iter().all(|d| done.contains(d))
                    {
                        continue;
                    }
                    if phase == Phase::Work && held.iter().any(|h| overlaps(h, &task)) {
                        continue;
                    }
                    let Some(worker) = eligible_worker(
                        tx,
                        m,
                        i,
                        phase,
                        &Pool {
                            active: &active,
                            limits,
                            now,
                        },
                        may,
                    )?
                    else {
                        continue;
                    };
                    let token = Uuid::new_v4().to_string();
                    tx.execute(
                        "INSERT INTO reservations VALUES (?1,?2,?3,NULL)",
                        params![token, worker.provider, task.quota],
                    )
                    .map_err(db)?;
                    let autonomy = m.plan.autonomy;
                    let p = &mut m.progress[i];
                    p.next = None;
                    if phase == Phase::Work {
                        p.author = Some(worker.clone());
                        p.attempts += 1;
                        p.verify_status = None;
                        p.verify_output = None;
                        p.merged_at = None;
                    }
                    let claim = Claim {
                        token,
                        task,
                        worker: worker.clone(),
                        phase,
                    };
                    p.claim = Some(claim.clone());
                    let event = format!(
                        "{} started by {} for {}",
                        phase_word(phase),
                        worker.id,
                        p.id
                    );
                    if autonomy == Autonomy::Step {
                        m.status = MissionStatus::Paused;
                    }
                    result = Some(claim);
                    return Ok(Some(event));
                }
            }
            Ok(None)
        })?;
        Ok(result)
    }

    /// Ends a claim with an outcome, releasing its quota reservation.
    pub fn finish(
        &mut self,
        id: &str,
        token: &str,
        outcome: Outcome,
        now: i64,
        summary: Option<&str>,
        branch: Option<&str>,
    ) -> Result<(), String> {
        self.settle(id, token, outcome, now, summary, branch)
    }

    /// Recovers an interrupted claim after the mission was paused. Its reservation is released and the task waits again.
    pub fn recover(&mut self, id: &str, token: &str, now: i64) -> Result<(), String> {
        self.settle(id, token, Outcome::Interrupted, now, None, None)
    }

    fn settle(
        &mut self,
        id: &str,
        token: &str,
        outcome: Outcome,
        now: i64,
        summary: Option<&str>,
        branch: Option<&str>,
    ) -> Result<(), String> {
        self.change(id, |tx, m| {
            if outcome == Outcome::Interrupted && m.status != MissionStatus::Paused {
                return Err("Pause before recovery.".into());
            }
            let index = m
                .progress
                .iter()
                .position(|p| p.claim.as_ref().is_some_and(|c| c.token == token))
                .ok_or_else(|| "Stale task owner.".to_string())?;
            let retries = m.plan.retries;
            let p = &mut m.progress[index];
            let claim = p
                .claim
                .clone()
                .ok_or_else(|| "Stale task owner.".to_string())?;
            let phase = claim.phase;
            p.previous = Some(claim.worker.id.clone());
            if let Some(text) = summary {
                p.summary = Some(truncate_utf16(text, 2000).to_string());
            }
            if phase == Phase::Review && outcome == Outcome::Failed {
                p.feedback = p.summary.clone();
            }
            if outcome == Outcome::Passed {
                p.feedback = None;
            }
            if let Some(branch) = branch {
                p.branch = Some(branch.to_string());
            }
            if outcome == Outcome::Quota {
                tx.execute(
                    "INSERT OR REPLACE INTO exhausted VALUES (?1,?2)",
                    params![claim.worker.provider, now],
                )
                .map_err(db)?;
            }
            if matches!(outcome, Outcome::Quota | Outcome::Unavailable) && phase == Phase::Work {
                p.attempts -= 1;
            }
            tx.execute(
                "UPDATE reservations SET released=?1 WHERE token=?2",
                params![now, token],
            )
            .map_err(db)?;
            p.claim = None;
            if p.verify_status == Some(crate::model::VerifyStatus::Pending) {
                p.verify_status = None;
                p.verify_output = None;
            }
            p.state = next_state(outcome, phase, p.attempts, retries, p.state);
            let task_id = p.id.clone();
            let failed = p.state == TaskState::Failed;
            if m.progress.iter().all(|x| x.state == TaskState::Done) {
                m.status = MissionStatus::Complete;
            } else if failed || outcome == Outcome::Unavailable {
                m.status = MissionStatus::Paused;
            }
            Ok(Some(format!(
                "{} {} for {}",
                phase_word(phase),
                outcome.word(),
                task_id
            )))
        })
    }
}

fn next_state(
    outcome: Outcome,
    phase: Phase,
    attempts: i64,
    retries: i64,
    current: TaskState,
) -> TaskState {
    match outcome {
        Outcome::Passed => {
            if phase == Phase::Review {
                TaskState::Done
            } else {
                TaskState::Review
            }
        }
        Outcome::Unavailable => {
            if phase == Phase::Review {
                TaskState::Review
            } else {
                TaskState::Queued
            }
        }
        Outcome::Interrupted if phase == Phase::Review => TaskState::Review,
        Outcome::Quota => current,
        Outcome::Failed | Outcome::Interrupted => {
            if attempts <= retries {
                TaskState::Queued
            } else {
                TaskState::Failed
            }
        }
    }
}
