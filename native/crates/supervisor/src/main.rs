//! The session supervisor process started by the Dawsha window.
#![windows_subsystem = "windows"]

use dawsha_supervisor::paths::{new_credential, pipe_name};
use dawsha_supervisor::script_folder::remove_left_over;
use dawsha_supervisor::server::serve_and_save;
use std::time::Duration;

fn main() -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    dawsha_core::mac_env::init(false);
    // Everything this process starts inherits the job; when the supervisor ends, however it ends,
    // Windows closes the job and ends those programs too. Kept alive for the whole run.
    #[cfg(windows)]
    let _job = kill_children_on_exit();
    let credential = new_credential()?;
    // Off the start-up path: the temp folder can be large.
    std::thread::spawn(remove_old_shell_files);
    // A Mac has no such job: what a supervisor could not end itself is ended when the next one starts.
    std::thread::spawn(dawsha_winsafe::leftovers::end_left_over);
    let served = serve_and_save(&pipe_name(), credential, Duration::from_secs(30));
    dawsha_winsafe::leftovers::end_own();
    served
}

fn remove_old_shell_files() {
    let running = dawsha_winsafe::process_exists;
    if let Err(error) = remove_left_over(&std::env::temp_dir(), running) {
        dawsha_supervisor::paths::log(&format!("could not look for old shell files: {error}"));
    }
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
