//! Writes runs and rules on one thread of its own, in the order they changed, so the window's thread never waits for the
//! disk.

use dawsha_orchestrator::rules::Rules;
use dawsha_orchestrator::store::Store;
use dawsha_orchestrator::Run;
use std::sync::{mpsc, Arc, Mutex};

enum Job {
    Run(Arc<Run>),
    Rules(Rules),
    Remove(String),
    Flush(mpsc::Sender<()>),
}

#[derive(Debug)]
pub struct Saver {
    jobs: mpsc::Sender<Job>,
    failed: Arc<Mutex<Option<String>>>,
    pub store: Store,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Job")
    }
}

impl Drop for Saver {
    /// What was asked for is written before the app goes.
    fn drop(&mut self) {
        self.flush();
    }
}

impl Saver {
    pub fn new(store: Store) -> Self {
        let (jobs, work) = mpsc::channel::<Job>();
        let failed = Arc::new(Mutex::new(None));
        let (own, noted) = (store.clone(), Arc::clone(&failed));
        std::thread::spawn(move || {
            for job in work {
                let result = match job {
                    Job::Run(run) => own.save(&run),
                    Job::Rules(rules) => own.save_rules(&rules),
                    Job::Remove(id) => own.remove(&id),
                    Job::Flush(done) => {
                        let _ = done.send(());
                        Ok(())
                    }
                };
                if let (Err(error), Ok(mut held)) = (result, noted.lock()) {
                    *held = Some(error);
                }
            }
        });
        Self {
            jobs,
            failed,
            store,
        }
    }

    fn send(&self, job: Job) {
        // The thread lives as long as this end of the channel.
        let _ = self.jobs.send(job);
    }

    pub fn run(&self, run: Arc<Run>) {
        self.send(Job::Run(run));
    }

    pub fn rules(&self, rules: Rules) {
        self.send(Job::Rules(rules));
    }

    pub fn remove(&self, id: &str) {
        self.send(Job::Remove(id.to_string()));
    }

    /// Waits until everything asked for is written.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        self.send(Job::Flush(done));
        let _ = wait.recv();
    }

    /// The last write that failed, once.
    pub fn take_error(&self) -> Option<String> {
        self.failed.lock().ok()?.take()
    }
}
