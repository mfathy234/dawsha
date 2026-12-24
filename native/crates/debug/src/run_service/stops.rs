//! Stopping, stopping all, and restarting apps.

use super::*;

impl RunService {
    /// Stops an app. A second stop while one is in progress returns at once.
    pub fn stop(&self, app_id: &str) -> DebugResult<()> {
        let target = self.inner.with_apps(|apps, events| {
            let rec = apps
                .iter_mut()
                .find(|rec| rec.app.id == app_id && is_active(rec.app.status) && !rec.stopping)?;
            rec.cancelled = true;
            rec.stopping = true;
            rec.app.status = AppStatus::Stopping;
            events.push(apps_event(apps));
            let rec = apps.iter().find(|rec| rec.app.id == app_id)?;
            Some((rec.app.session_id.clone(), rec.pid, Arc::clone(&rec.exited)))
        });
        let Some((session_id, pid, exited)) = target else {
            return Ok(());
        };
        let outcome = self.stop_process(session_id, pid, &exited, app_id);
        match outcome {
            Ok(()) => {
                if !exited.wait_for(STOP_WAIT) {
                    self.inner
                        .find(app_id, |rec, _| rec.finish(AppStatus::Exited, None));
                    self.inner.publish();
                }
                Ok(())
            }
            Err(error) => {
                self.inner.find(app_id, |rec, events| {
                    rec.stopping = false;
                    if rec.app.status == AppStatus::Stopping {
                        rec.set_status(AppStatus::Running, None);
                    }
                    rec.append(
                        "\nCould not stop this app. Try Stop again.\n",
                        OutputCategory::Stderr,
                        events,
                    );
                    events.push(apps_event(&[]));
                });
                self.inner.publish();
                Err(error)
            }
        }
    }

    fn stop_process(
        &self,
        session_id: Option<String>,
        pid: Option<u32>,
        exited: &apps::ExitSignal,
        app_id: &str,
    ) -> DebugResult<()> {
        if let Some(session_id) = session_id {
            let _ = self
                .inner
                .deps
                .sessions
                .control(&session_id, crate::model::DebugControl::Stop);
            return Ok(());
        }
        match pid {
            Some(pid) => {
                let killed = (self.inner.deps.killer)(pid);
                if let Err(error) = killed {
                    if !self.exited_flag(app_id) {
                        return Err(error);
                    }
                }
                Ok(())
            }
            None => {
                let _ = exited;
                self.inner
                    .find(app_id, |rec, _| rec.finish(AppStatus::Exited, None));
                Ok(())
            }
        }
    }

    fn exited_flag(&self, app_id: &str) -> bool {
        self.inner
            .find(app_id, |rec, _| rec.saw_exit)
            .unwrap_or(true)
    }

    /// Stops every active app of a folder.
    pub fn stop_all(&self, folder: &str) {
        let ids: Vec<String> = self.inner.with_apps(|apps, _| {
            apps.iter()
                .filter(|rec| rec.app.folder == folder && is_active(rec.app.status))
                .map(|rec| rec.app.id.clone())
                .collect()
        });
        for id in ids {
            let _ = self.stop(&id);
        }
    }

    /// Stops an app and starts it again in the same mode, through the same checks.
    pub fn restart(&self, app_id: &str) -> RunOutcome {
        let found = self.inner.find(app_id, |rec, _| {
            (
                rec.app.folder.clone(),
                rec.app.mode,
                rec.config.base.id.clone(),
                rec.options.clone(),
                rec.pid,
                Arc::clone(&rec.exited),
            )
        });
        let Some((folder, mode, config_id, options, pid, exited)) = found else {
            return RunOutcome::Error("That app is no longer there.".to_string());
        };
        if self.stop(app_id).is_err() {
            return RunOutcome::Error(STOP_FAILURE_MESSAGE.to_string());
        }
        if !exited.wait_for(RESTART_WAIT) {
            let Some(pid) = pid else {
                return RunOutcome::Error(STOP_FAILURE_MESSAGE.to_string());
            };
            if (self.inner.deps.killer)(pid).is_err() || !exited.wait_for(RESTART_WAIT) {
                self.inner.find(app_id, |rec, events| {
                    rec.append(
                        &format!("\n{STOP_FAILURE_MESSAGE}\n"),
                        OutputCategory::Stderr,
                        events,
                    );
                });
                self.inner.publish();
                return RunOutcome::Error(STOP_FAILURE_MESSAGE.to_string());
            }
        }
        self.remove(app_id);
        self.run(&folder, &config_id, mode, options)
    }
}
