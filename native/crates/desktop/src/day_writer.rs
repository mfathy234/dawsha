//! Writes the day record on its own thread, so the window never waits for the disk.

use crate::day_record::{self, Entry};
use chrono::NaiveDate;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// The longest the window waits for the thread, on the way out and to delete.
const WAIT: Duration = Duration::from_secs(2);

enum Job {
    Append(NaiveDate, Vec<Entry>),
    Prune(NaiveDate),
    Clear(Sender<io::Result<()>>),
    Flush(Sender<()>),
}

type Failure = Arc<Mutex<Option<String>>>;

#[derive(Debug)]
pub struct Writer {
    jobs: Sender<Job>,
    failed: Failure,
}

fn keep(failed: &Failure, done: io::Result<()>) {
    if let Err(error) = done {
        *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(error.to_string());
    }
}

fn run(folder: &Path, jobs: &Receiver<Job>, failed: &Failure) {
    for job in jobs {
        match job {
            Job::Append(date, entries) => {
                keep(failed, day_record::append(folder, date, &entries));
            }
            Job::Prune(today) => keep(failed, day_record::prune(folder, today)),
            // Nobody waiting for the answer is no trouble.
            Job::Clear(done) => {
                let _ = done.send(day_record::clear(folder));
            }
            Job::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

impl Writer {
    pub fn start(folder: PathBuf) -> io::Result<Self> {
        let (jobs, taken) = channel();
        let failed = Failure::default();
        let seen = Arc::clone(&failed);
        std::thread::Builder::new()
            .name("day-record".into())
            .spawn(move || run(&folder, &taken, &seen))?;
        Ok(Self { jobs, failed })
    }

    fn send(&self, job: Job) {
        if self.jobs.send(job).is_err() {
            keep(
                &self.failed,
                Err(io::Error::other("the record's writer stopped")),
            );
        }
    }

    pub fn append(&self, date: NaiveDate, entries: Vec<Entry>) {
        self.send(Job::Append(date, entries));
    }

    pub fn prune(&self, today: NaiveDate) {
        self.send(Job::Prune(today));
    }

    pub fn clear(&self) -> io::Result<()> {
        let (done, answer) = channel();
        self.send(Job::Clear(done));
        answer.recv_timeout(WAIT).map_err(io::Error::other)?
    }

    pub fn flush(&self) {
        let (done, answer) = channel();
        self.send(Job::Flush(done));
        // A disk that hangs does not hold the app open.
        let _ = answer.recv_timeout(WAIT);
    }

    /// What went wrong since the last look.
    pub fn failure(&self) -> Option<String> {
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}
