//! The start paths: plain runs, debug sessions, Hot Reload, the build lane and early exits.

use super::*;

impl RunService {
    pub(super) fn launch_plain(&self, id: &str, plan: &Plan, args: &str) -> Result<(), String> {
        let spec = prepare_run_command(&command_of(&plan.config, args))
            .map_err(|error| error.message().to_string())?;
        let cwd =
            run_path(&plan.root, &plan.config.base.cwd, true).unwrap_or_else(|_| plan.root.clone());
        spawn_app(&self.inner, id, &spec, &cwd, &plan.env, false)
            .map_err(|error| error.to_string())?;
        self.set_status(id, AppStatus::Running);
        Ok(())
    }

    pub(super) fn debug_start(&self, id: &str, plan: &Plan) -> Result<RunOutcome, String> {
        let root_text = plan.root.to_string_lossy().to_string();
        let mut dll = None;
        if let (ConfigKind::Net, Some(project)) =
            (plan.config.base.kind, plan.config.project.clone())
        {
            let Some(problems) = self.lane_build(id, &plan.root, &project) else {
                return Ok(self.stopped_early(id));
            };
            if has_errors(&problems) {
                return Ok(self.fail_build(id, problems));
            }
            dll = io::target_path(&self.inner, &project, &plan.root);
            if self.cancelled(id) {
                return Ok(self.stopped_early(id));
            }
            if dll.is_none() {
                self.fail_exit(id);
                return Ok(RunOutcome::Error(
                    "Could not find the built program of this project.".to_string(),
                ));
            }
        }
        let saved = self
            .inner
            .deps
            .sessions
            .saved(&root_text)
            .map_err(|error| error.message().to_string())?;
        if self.cancelled(id) {
            return Ok(self.stopped_early(id));
        }
        let exceptions: Vec<ExceptionFilter> = if saved.exceptions.is_empty() {
            default_exception_filters()
        } else {
            saved.exceptions.clone()
        };
        let mut env: Vec<(String, String)> = std::env::vars().collect();
        env.retain(|(key, _)| !plan.env.iter().any(|(name, _)| name == key));
        env.extend(plan.env.iter().cloned());
        let input = LaunchInput {
            config: &plan.config,
            root: &root_text,
            cwd: &plan.root.to_string_lossy(),
            app_id: id,
            env: &env,
            dll: dll.as_deref(),
            extra_args: &plan.args,
            breakpoints: &saved.files,
            exceptions: &exceptions,
            toolchain: self.inner.deps.toolchain.as_ref(),
            fake_adapter: self.inner.deps.fake_adapter.as_deref(),
        };
        let request = match build_launch_request(&input) {
            LaunchResult::Ready(request) => *request,
            LaunchResult::Error(message) => {
                self.remove(id);
                return Ok(RunOutcome::Error(explain_debug_error(&message)));
            }
            LaunchResult::Missing(missing) => {
                self.remove(id);
                return Ok(RunOutcome::DebuggerMissing {
                    toolchain: self.inner.deps.toolchain.status(missing),
                });
            }
        };
        self.set_status(id, AppStatus::Starting);
        if self.cancelled(id) {
            return Ok(self.stopped_early(id));
        }
        let session = self
            .inner
            .deps
            .sessions
            .start(request)
            .map_err(|error| error.message().to_string())?;
        self.inner
            .find(id, |rec, _| rec.app.session_id = Some(session.id.clone()));
        if self.cancelled(id) {
            let _ = self
                .inner
                .deps
                .sessions
                .control(&session.id, crate::model::DebugControl::Stop);
            return Ok(self.stopped_early(id));
        }
        let starting = self
            .inner
            .find(id, |rec, _| rec.app.status == AppStatus::Starting)
            .unwrap_or(false);
        if starting {
            self.set_status(id, AppStatus::Running);
        }
        let app = self
            .app_of(id)
            .ok_or_else(|| "The app is gone.".to_string())?;
        Ok(RunOutcome::Ok(app))
    }

    pub(super) fn hot_start(
        &self,
        id: &str,
        plan: &Plan,
        project: &str,
    ) -> Result<RunOutcome, String> {
        let guard = self.inner.deps.lane.acquire(&plan.root.to_string_lossy());
        self.inner.find(id, |rec, _| rec.lane = Some(guard));
        if self.cancelled(id) {
            return Ok(self.stopped_early(id));
        }
        let profile_tail: Vec<String> = match &plan.config.profile {
            Some(profile) => vec!["--launch-profile".into(), profile.clone()],
            None => vec!["--no-launch-profile".into()],
        };
        let mut args: Vec<String> = vec![
            "watch".into(),
            "--non-interactive".into(),
            "--project".into(),
            project.into(),
            "run".into(),
            "--".into(),
        ];
        args.extend(profile_tail);
        if !plan.config.app_args.is_empty() {
            args.push("--".into());
            args.extend(plan.config.app_args.iter().cloned());
        }
        let command = io::command_for(
            &plan.config.base.id,
            &plan.config.base.name,
            &plan.config.base.cwd,
            &plan.config.base.source,
            "dotnet watch",
            "dotnet",
            args,
        );
        let spec = prepare_run_command(&command).map_err(|error| error.message().to_string())?;
        self.set_status(id, AppStatus::Building);
        let cwd =
            run_path(&plan.root, &plan.config.base.cwd, true).unwrap_or_else(|_| plan.root.clone());
        spawn_app(&self.inner, id, &spec, &cwd, &plan.env, true)
            .map_err(|error| error.to_string())?;
        self.release_later(id);
        self.early_outcome(id, RunMode::Hot, plan)
    }

    /// Gives up the build lane once the app is up, or after `HOT_READY`, and moves a building app to running.
    pub(super) fn release_later(&self, id: &str) {
        let inner = Arc::clone(&self.inner);
        let app_id = id.to_string();
        let Some(exited) = io::exit_signal(&self.inner, id) else {
            return;
        };
        std::thread::spawn(move || {
            if exited.wait_for(HOT_READY) {
                return;
            }
            inner.find(&app_id, |rec, _| {
                rec.lane = None;
                if rec.app.status == AppStatus::Building {
                    rec.set_status(AppStatus::Running, None);
                }
            });
            inner.publish();
        });
    }

    /// Runs `dotnet build` for the project under the checkout's lane. None when the start was stopped while waiting.
    pub(super) fn lane_build(
        &self,
        id: &str,
        root: &Path,
        project: &str,
    ) -> Option<Vec<BuildProblem>> {
        let _guard = self.inner.deps.lane.acquire(&root.to_string_lossy());
        if self.cancelled(id) {
            return None;
        }
        Some(io::run_build(&self.inner, id, project, root))
    }

    pub(super) fn early_outcome(
        &self,
        id: &str,
        mode: RunMode,
        plan: &Plan,
    ) -> Result<RunOutcome, String> {
        if mode != RunMode::Debug {
            if let Some(exited) = io::exit_signal(&self.inner, id) {
                if exited.wait_for(self.inner.deps.early_exit.max(Duration::ZERO)) {
                    let (failed, ring) = self
                        .inner
                        .find(id, |rec, _| {
                            (rec.app.status == AppStatus::Failed, rec.ring.clone())
                        })
                        .unwrap_or((false, String::new()));
                    if failed {
                        if let Some(port) = port_in_use(&ring) {
                            let owner = self.inner.deps.ports.owner(port);
                            return Ok(RunOutcome::PortInUse {
                                config_id: plan.config.base.id.clone(),
                                port,
                                owner,
                            });
                        }
                        let last = tail_line(&ring);
                        let name = &plan.config.base.app;
                        return Ok(RunOutcome::Error(if last.is_empty() {
                            format!("{name} stopped right away.")
                        } else {
                            format!("{name} stopped right away: {last}")
                        }));
                    }
                }
            }
        }
        match self.app_of(id) {
            Some(app) => Ok(RunOutcome::Ok(app)),
            None => Ok(RunOutcome::Error("The app is gone.".to_string())),
        }
    }
}
