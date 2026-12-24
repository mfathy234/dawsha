//! Trust, limit and debugger checks run before an app starts.

use super::*;

impl RunService {
    pub(super) fn check_trust(
        &self,
        root: &str,
        config: &ResolvedConfig,
    ) -> Result<(), RunOutcome> {
        let Some(trust) = &self.inner.deps.trust else {
            return Ok(());
        };
        if !config.base.custom && !config.needs_trust {
            return Ok(());
        }
        let hash = config_hash(&fields_of(config));
        let known = trust.get(root, &config.base.id);
        if known.as_deref() == Some(hash.as_str()) {
            return Ok(());
        }
        Err(RunOutcome::NeedsTrust(TrustPrompt {
            config_id: config.base.id.clone(),
            name: config.base.name.clone(),
            command: config.base.command.clone(),
            args: config.base.args.clone(),
            cwd: config.base.cwd.clone(),
            env: config.base.env.clone(),
            reason: if known.is_some() {
                TrustReason::Changed
            } else {
                TrustReason::New
            },
            hash,
        }))
    }

    pub(super) fn check_limits(
        &self,
        root: &str,
        config: &ResolvedConfig,
        mode: RunMode,
    ) -> Result<(), RunOutcome> {
        let project = config.project.clone();
        self.inner.with_apps(|apps, _| {
            let active = active_of(apps);
            if active.len() >= MAX_RUNNING {
                return Err(RunOutcome::Error("Eight apps are already running. Stop one first.".to_string()));
            }
            let same_project = |rec: &Rec| rec.app.folder == root && project.is_some() && rec.config.project == project;
            if active.iter().any(|rec| same_project(rec) && rec.app.mode != mode && (rec.app.mode == RunMode::Hot || mode == RunMode::Hot)) {
                return Err(RunOutcome::Error("Hot Reload and Run or Debug cannot use the same project at once. Stop the other run first.".to_string()));
            }
            if active.iter().any(|rec| rec.app.folder == root && rec.app.config_id == config.base.id) {
                return Err(RunOutcome::Error(format!("{} is already running. Stop it before starting it again.", config.base.app)));
            }
            if active.iter().any(|rec| same_project(rec) && (rec.app.mode == RunMode::Hot || mode == RunMode::Hot)) {
                return Err(RunOutcome::Error("Hot Reload cannot share a project with another run. Stop the other run first.".to_string()));
            }
            Ok(())
        })
    }

    pub(super) fn check_debugger(&self, config: &ResolvedConfig) -> Result<(), RunOutcome> {
        let toolchain = &self.inner.deps.toolchain;
        let prefer = match config.base.kind {
            ConfigKind::Net => Some(toolchain.dotnet_debugger()),
            ConfigKind::Node => Some(ToolchainId::JsDebug),
            ConfigKind::Python => Some(ToolchainId::DebugPy),
            _ => None,
        };
        let Some(prefer) = prefer else { return Ok(()) };
        let first = toolchain.status(prefer);
        let fallback = if prefer == ToolchainId::SharpDbg {
            toolchain.status(ToolchainId::NetCoreDbg).installed
        } else {
            false
        };
        if !first.installed && !fallback {
            return Err(RunOutcome::DebuggerMissing { toolchain: first });
        }
        Ok(())
    }
}
