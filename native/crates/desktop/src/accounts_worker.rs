//! The accounts worker: one thread that keeps the accounts service open and runs every account read and change in the
//! order they were sent. The window sends work and collects the answers on its tick, so no account call blocks it.

use crate::services::{
    change_accounts, refresh_accounts, AccountOp, AccountsLocations, AccountsUpdate, Clock, NO_HOME,
};
use dawsha_accounts::{AccountsService, Cipher, HttpSend};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// The sentence shown when the worker thread is gone and cannot take more work.
const WORKER_STOPPED: &str =
    "The accounts worker stopped. Reopen Dawsha Native to use accounts again.";

/// One piece of account work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountsJob {
    /// Read the accounts and fetch the limits that are due. `force` is the fetch asked for when the tab opens.
    Refresh { force: bool },
    /// Save, switch or remove an account, then read the accounts.
    Change(AccountOp),
}

/// The answer to one job: the accounts to show, or why they could not be read.
pub type Reply = Result<AccountsUpdate, String>;

type Request = (Option<AccountsLocations>, AccountsJob);

/// The handle the window keeps. Jobs go to the thread in the order they are sent; answers wait until `poll` takes them.
pub struct AccountsWorker {
    jobs: Sender<Request>,
    replies: Receiver<Reply>,
    pending: usize,
}

impl AccountsWorker {
    /// Starts the thread. `open` builds the service the first time a job needs these locations, on that thread, so
    /// nothing is read until someone asks for accounts.
    pub fn spawn<C, H, F>(clock: Clock, open: F) -> Self
    where
        C: Cipher,
        H: HttpSend,
        F: Fn(&AccountsLocations, Clock) -> AccountsService<C, H> + Send + 'static,
    {
        let (jobs, requests) = channel();
        let (answers, replies) = channel();
        let _ = std::thread::Builder::new()
            .name("dawsha-accounts".into())
            .spawn(move || serve(&requests, &answers, &clock, &open));
        Self {
            jobs,
            replies,
            pending: 0,
        }
    }

    /// Queues one job for these locations (None when the home folder is unknown). Fails only when the thread is gone.
    pub fn submit(
        &mut self,
        locations: Option<AccountsLocations>,
        job: AccountsJob,
    ) -> Result<(), String> {
        self.jobs
            .send((locations, job))
            .map_err(|_| WORKER_STOPPED.to_string())?;
        self.pending += 1;
        Ok(())
    }

    /// The answers that have arrived since the last call, oldest first.
    pub fn poll(&mut self) -> Vec<Reply> {
        let mut answers = Vec::new();
        while let Ok(reply) = self.replies.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            answers.push(reply);
        }
        answers
    }

    /// True while a job has been sent and its answer has not been polled yet.
    pub fn busy(&self) -> bool {
        self.pending > 0
    }
}

fn serve<C, H, F>(requests: &Receiver<Request>, answers: &Sender<Reply>, clock: &Clock, open: &F)
where
    C: Cipher,
    H: HttpSend,
    F: Fn(&AccountsLocations, Clock) -> AccountsService<C, H>,
{
    let mut open_service: Option<(AccountsLocations, AccountsService<C, H>)> = None;
    while let Ok((locations, job)) = requests.recv() {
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
        if answers.send(reply).is_err() {
            break;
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
        AccountsJob::Change(op) => change_accounts(service, op, now),
    }?;
    reply.view.agent_accounts = crate::services::read_agent_accounts(locations);
    Ok(reply)
}
