//! The accounts worker: one thread that keeps the accounts service open and runs every account read and change in the
//! order they were sent. The window sends work and collects the answers on its tick, so no account call blocks it.

use crate::services::{
    change_accounts, refresh_accounts, AccountOp, AccountsLocations, AccountsUpdate, Clock, NO_HOME,
};
use dawsha_accounts::{AccountsService, Cipher, HttpSend};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The sentence shown when the worker thread is gone and cannot take more work.
const WORKER_STOPPED: &str = "The accounts worker stopped. Reopen Dawsha to use accounts again.";

/// How often a login that Claude renewed is copied to the other places that use it.
/// Every look at the macOS keychain starts a program, so there it is less often.
const SHARE_EVERY: Duration = Duration::from_secs(if cfg!(target_os = "macos") { 15 } else { 2 });

/// One piece of account work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountsJob {
    /// Read the accounts and fetch the limits that are due. `force` is the fetch asked for when the tab opens.
    Refresh { force: bool },
    /// Read accounts without contacting the usage API.
    Read,
    /// Save, switch or remove an account, then read the accounts.
    Change(AccountOp),
}

/// The answer to one job: the accounts to show, or why they could not be read.
pub type Reply = Result<AccountsUpdate, String>;

type Request = (u64, Option<AccountsLocations>, AccountsJob);

/// The handle the window keeps. Jobs go to the thread in the order they are sent; answers wait until `poll` takes them.
pub struct AccountsWorker {
    jobs: Sender<Request>,
    replies: Receiver<(u64, Reply)>,
    pending: usize,
    next_id: u64,
    quiet: std::collections::HashSet<u64>,
}

impl AccountsWorker {
    /// Starts the thread and resumes any interrupted account work at launch. `open` runs on the worker thread.
    pub fn spawn<C, H, F>(clock: Clock, initial: Option<AccountsLocations>, open: F) -> Self
    where
        C: Cipher,
        H: HttpSend,
        F: Fn(&AccountsLocations, Clock) -> AccountsService<C, H> + Send + 'static,
    {
        let (jobs, requests) = channel();
        let (answers, replies) = channel();
        let _ = std::thread::Builder::new()
            .name("dawsha-accounts".into())
            .spawn(move || serve(&requests, &answers, &clock, initial, &open));
        Self {
            jobs,
            replies,
            pending: 0,
            next_id: 1,
            quiet: Default::default(),
        }
    }

    /// Queues one job for these locations (None when the home folder is unknown). Fails only when the thread is gone.
    pub fn submit(
        &mut self,
        locations: Option<AccountsLocations>,
        job: AccountsJob,
    ) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.jobs
            .send((id, locations, job))
            .map_err(|_| WORKER_STOPPED.to_string())?;
        self.pending += 1;
        Ok(id)
    }

    /// [`AccountsWorker::submit`] for a background read: it does not count as busy, so the person is not held back.
    pub fn submit_quiet(
        &mut self,
        locations: Option<AccountsLocations>,
        job: AccountsJob,
    ) -> Result<u64, String> {
        let id = self.submit(locations, job)?;
        self.quiet.insert(id);
        self.pending = self.pending.saturating_sub(1);
        Ok(id)
    }

    /// The answers that have arrived since the last call, oldest first.
    pub fn poll(&mut self) -> Vec<(u64, Reply)> {
        let mut answers = Vec::new();
        while let Ok(reply) = self.replies.try_recv() {
            // Id 0 is the worker's own poll, which nobody submitted.
            if reply.0 != 0 && !self.quiet.remove(&reply.0) {
                self.pending = self.pending.saturating_sub(1);
            }
            answers.push(reply);
        }
        answers
    }

    /// True while a job has been sent and its answer has not been polled yet.
    pub fn busy(&self) -> bool {
        self.pending > 0
    }
}

fn serve<C, H, F>(
    requests: &Receiver<Request>,
    answers: &Sender<(u64, Reply)>,
    clock: &Clock,
    initial: Option<AccountsLocations>,
    open: &F,
) where
    C: Cipher,
    H: HttpSend,
    F: Fn(&AccountsLocations, Clock) -> AccountsService<C, H>,
{
    let mut open_service: Option<(AccountsLocations, AccountsService<C, H>)> = initial.map(|loc| {
        let service = open(&loc, Arc::clone(clock));
        (loc, service)
    });
    let mut last_poll = Instant::now();
    let mut last_shared: Option<Instant> = None;
    if let Some((locations, service)) = open_service.as_mut() {
        if let Some(reply) = poll_service(service, locations, clock()) {
            if answers.send((0, reply)).is_err() {
                return;
            }
        }
    }
    loop {
        let request = match requests.recv_timeout(Duration::from_millis(100)) {
            Ok(request) => request,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                let Some((locations, service)) = open_service.as_mut() else {
                    continue;
                };
                if last_shared.is_none_or(|at| at.elapsed() >= SHARE_EVERY) {
                    // What went wrong is tried again next time.
                    let _ = service.keep_in_step();
                    last_shared = Some(Instant::now());
                }
                if last_poll.elapsed() < Duration::from_millis(200) || !service.busy() {
                    continue;
                }
                last_poll = Instant::now();
                if let Some(reply) = poll_service(service, locations, clock()) {
                    if answers.send((0, reply)).is_err() {
                        break;
                    }
                }
                continue;
            }
        };
        let (id, locations, job) = request;
        let reply = match locations {
            None => Err(NO_HOME.to_string()),
            Some(loc) => {
                if open_service.as_ref().is_none_or(|(at, _)| *at != loc) {
                    let service = open(&loc, Arc::clone(clock));
                    open_service = Some((loc, service));
                }
                match open_service.as_mut() {
                    Some((at, service)) => perform(service, at, &job, clock()),
                    None => Err(NO_HOME.to_string()),
                }
            }
        };
        if answers.send((id, reply)).is_err() {
            break;
        }
        last_poll = Instant::now();
    }
}

fn poll_service<C: Cipher, H: HttpSend>(
    service: &mut AccountsService<C, H>,
    locations: &AccountsLocations,
    now: i64,
) -> Option<Reply> {
    let had_pending = match service.report() {
        Ok(report) => report.pending_add.is_some(),
        Err(error) => return Some(Err(error)),
    };
    match service.poll() {
        Err(error) => Some(Err(error)),
        Ok(added) => {
            let report = match service.report() {
                Ok(report) => report,
                Err(error) => return Some(Err(error)),
            };
            let pending = report.pending_add.is_some();
            if added.is_none() && (!had_pending || pending) {
                return None;
            }
            let mut update = AccountsUpdate {
                view: crate::accounts_view::AccountsView::build(&report, now),
                report: Some(report),
                message: added.map(|account| format!("Added {} to Dawsha.", account.label)),
                claude_limits: service.current_limits(),
            };
            update.view.agent_accounts = crate::services::read_agent_accounts(locations);
            Some(Ok(update))
        }
    }
}

fn perform<C: Cipher, H: HttpSend>(
    service: &mut AccountsService<C, H>,
    locations: &AccountsLocations,
    job: &AccountsJob,
    now: i64,
) -> Reply {
    let mut reply = match job {
        AccountsJob::Refresh { force } => refresh_accounts(service, *force, now),
        AccountsJob::Read => crate::services::read_accounts(service, now),
        AccountsJob::Change(op) => change_accounts(service, op, now),
    }?;
    if let AccountsJob::Change(op) = job {
        crate::services::forget_home(locations, op, &mut reply);
    }
    reply.view.agent_accounts = crate::services::read_agent_accounts(locations);
    Ok(reply)
}
