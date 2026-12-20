//! The session supervisor process started by the Dawsha Native window.
#![windows_subsystem = "windows"]

use dawsha_supervisor::paths::{new_credential, pipe_name};
use dawsha_supervisor::server::serve;
use std::time::Duration;

fn main() -> std::io::Result<()> {
    // Everything this process starts inherits the job; when the supervisor ends, however it ends,
    // Windows closes the job and ends those programs too. Kept alive for the whole run.
    #[cfg(windows)]
    let _job = kill_children_on_exit();
    let credential = new_credential()?;
    serve(&pipe_name(), credential, Duration::from_secs(30))
}

#[cfg(windows)]
fn kill_children_on_exit() -> Option<win32job::Job> {
    let mut info = win32job::ExtendedLimitInfo::new();
    info.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&info).ok()?;
    match job.assign_current_process() {
        Ok(()) => Some(job),
        Err(e) => {
            dawsha_supervisor::paths::log(&format!("could not join a job object: {e:?}"));
            None
        }
    }
}
