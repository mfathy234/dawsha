//! Azure builds, PR statuses, linked work items, reruns and environment deployments.

use crate::azure::AzureProvider;
use crate::azure_types::{AzurePr, Build, Page, Scope};
use crate::model::{branch_name, Deployment, Pipeline, PipelineStatus};
use crate::provider::{encode_component as encode, unavailable_note, DevopsError};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrStatus {
    id: u64,
    state: String,
    context: StatusContext,
}

#[derive(Debug, Deserialize)]
struct StatusContext {
    name: String,
}

#[derive(Debug, Deserialize)]
struct LinkedRef {
    id: String,
}

#[derive(Debug, Deserialize)]
struct EnvironmentRef {
    id: u64,
    name: String,
}

#[derive(Debug, Deserialize)]
struct Owner {
    id: u64,
}

#[derive(Debug, Deserialize)]
struct DeploymentRecord {
    owner: Option<Owner>,
    result: Option<String>,
}

/// The work items a pull request links to, and the notice when that read failed.
pub(crate) struct LinkedItems {
    pub items: Vec<u64>,
    pub notices: Vec<String>,
}

/// The merge ref Azure builds a pull request on.
pub(crate) fn merge_ref(id: u64) -> String {
    format!("refs/pull/{id}/merge")
}

fn with_note(error: DevopsError, section: &str, permission: &str) -> DevopsError {
    DevopsError::new(error.state, unavailable_note(&error, section, permission))
}

fn build_status(build: &Build) -> PipelineStatus {
    if build.status != "completed" {
        return if build.status == "cancelling" {
            PipelineStatus::Unknown
        } else {
            PipelineStatus::Running
        };
    }
    match build.result.as_deref() {
        Some("succeeded") => PipelineStatus::Passed,
        Some("failed" | "partiallySucceeded") => PipelineStatus::Failed,
        _ => PipelineStatus::Unknown,
    }
}

fn check_status(state: &str) -> PipelineStatus {
    match state {
        "succeeded" => PipelineStatus::Passed,
        "failed" | "error" => PipelineStatus::Failed,
        "pending" => PipelineStatus::Running,
        _ => PipelineStatus::Unknown,
    }
}

impl AzureProvider<'_> {
    /// The latest build per pipeline definition on the merge ref of a pull request.
    pub(crate) fn pr_builds(&self, id: u64) -> Result<Vec<Build>, DevopsError> {
        let repo = self.repo_id()?;
        let path = format!(
            "build/builds?branchName={}&repositoryId={}&repositoryType=TfsGit&queryOrder=queueTimeDescending&$top=50",
            encode(&merge_ref(id)),
            encode(&repo)
        );
        let result: Page<Build> = self.api(&path, "GET", None)?;
        let mut definitions: Vec<u64> = Vec::new();
        Ok(result
            .value
            .into_iter()
            .filter(|build| {
                if definitions.contains(&build.definition.id) {
                    return false;
                }
                definitions.push(build.definition.id);
                true
            })
            .collect())
    }

    /// The builds and PR statuses of a pull request. A failed read leaves a notice and an empty list.
    pub(crate) fn pipeline_status(&self, id: u64) -> (Vec<Pipeline>, Vec<String>) {
        let mut notices = Vec::new();
        let builds = self.pr_builds(id).unwrap_or_else(|error| {
            notices.push(unavailable_note(&error, "Builds", "Build read"));
            Vec::new()
        });
        let statuses: Vec<PrStatus> = match self.api::<Page<PrStatus>>(
            &format!("{}/statuses", self.pr_path(id)),
            "GET",
            None,
        ) {
            Ok(page) => page.value,
            Err(error) => {
                notices.push(unavailable_note(&error, "PR statuses", "Code read"));
                Vec::new()
            }
        };
        let mut pipelines: Vec<Pipeline> = builds
            .iter()
            .map(|build| Pipeline {
                id: build.id.to_string(),
                name: format!("{} #{}", build.definition.name, build.build_number),
                status: build_status(build),
                rerunnable: build.status == "completed",
            })
            .collect();
        let mut names: Vec<String> = Vec::new();
        for entry in statuses {
            if names.contains(&entry.context.name) {
                continue;
            }
            names.push(entry.context.name.clone());
            pipelines.push(Pipeline {
                id: format!("status-{}", entry.id),
                name: entry.context.name,
                status: check_status(&entry.state),
                rerunnable: false,
            });
        }
        (pipelines, notices)
    }

    /// The stories a pull request links to. A failed read leaves no links and one notice.
    pub(crate) fn linked_work_items(&self, id: u64) -> LinkedItems {
        match self.api::<Page<LinkedRef>>(&format!("{}/workitems", self.pr_path(id)), "GET", None) {
            Ok(linked) => LinkedItems {
                items: linked
                    .value
                    .iter()
                    .filter_map(|item| item.id.parse::<u64>().ok())
                    .filter(|id| *id > 0)
                    .collect(),
                notices: Vec::new(),
            },
            Err(error) => LinkedItems {
                items: Vec::new(),
                notices: vec![unavailable_note(
                    &error,
                    "Linked work items",
                    "Work Items read",
                )],
            },
        }
    }

    /// Queues the same pipeline again on the current source commit of the pull request.
    pub(crate) fn rerun(&self, id: u64, pipeline: &str) -> Result<(), DevopsError> {
        let builds = self.pr_builds(id)?;
        let pr: AzurePr = self.api(&self.pr_path(id), "GET", None)?;
        let build = builds
            .iter()
            .find(|candidate| {
                candidate.id.to_string() == pipeline && candidate.status == "completed"
            })
            .ok_or_else(|| DevopsError::unavailable("This pipeline run is no longer available."))?;
        let source_version = pr
            .last_merge_source_commit
            .as_ref()
            .map(|commit| commit.commit_id.clone())
            .ok_or_else(|| {
                DevopsError::unavailable("The current pull request commit is unavailable.")
            })?;
        let mut body = json!({
            "definition": { "id": build.definition.id },
            "sourceBranch": merge_ref(id),
            "sourceVersion": source_version,
        });
        if let Some(parameters) = &build.template_parameters {
            body["templateParameters"] = parameters.clone();
        }
        if let Some(parameters) = &build.parameters {
            body["parameters"] = json!(parameters);
        }
        let _: Value = self.api("build/builds", "POST", Some(&body))?;
        Ok(())
    }

    /// The latest succeeded build per environment, read from its deployment history with one build request.
    pub(crate) fn environment_deployments(&self) -> Result<Vec<Deployment>, DevopsError> {
        let environments: Page<EnvironmentRef> = self
            .fetch(
                "distributedtask/environments?$top=30",
                "GET",
                None,
                Scope::Project,
                "7.1-preview.1",
                None,
            )
            .map_err(|error| with_note(error.into_devops(), "Environments", "Environment read"))?;
        let repo_id = self
            .repo_id()
            .map_err(|error| with_note(error, "Deployment repositories", "Code read"))?;
        let mut deployments = Vec::new();
        for environment in &environments.value {
            let history: Value = self
                .api(
                    &format!(
                        "distributedtask/environments/{}/environmentdeploymentrecords?top=10",
                        environment.id
                    ),
                    "GET",
                    None,
                )
                .map_err(|error| with_note(error, "Deployment history", "Environment read"))?;
            let rows = history.get("value").unwrap_or(&history);
            let records: Vec<DeploymentRecord> =
                serde_json::from_value(rows.clone()).map_err(|_| {
                    DevopsError::unavailable("Azure DevOps could not complete the request.")
                })?;
            let succeeded: Vec<&DeploymentRecord> = records
                .iter()
                .filter(|record| {
                    record.owner.is_some() && record.result.as_deref() == Some("succeeded")
                })
                .collect();
            if succeeded.is_empty() {
                continue;
            }
            let mut ids: Vec<u64> = Vec::new();
            for record in &succeeded {
                if let Some(owner) = &record.owner {
                    if !ids.contains(&owner.id) {
                        ids.push(owner.id);
                    }
                }
            }
            let joined = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
            let builds: Page<Build> = self
                .api(&format!("build/builds?buildIds={joined}"), "GET", None)
                .map_err(|error| with_note(error, "Deployment build details", "Build read"))?;
            let latest = succeeded.iter().find_map(|record| {
                let owner = record.owner.as_ref()?.id;
                let build = builds.value.iter().find(|build| {
                    build.id == owner
                        && build
                            .repository
                            .as_ref()
                            .is_some_and(|repo| repo.id == repo_id)
                })?;
                Some((*record, build))
            });
            if let Some((record, build)) = latest {
                deployments.push(Deployment {
                    environment: environment.name.clone(),
                    branch: branch_name(&build.source_branch),
                    status: record
                        .result
                        .clone()
                        .unwrap_or_else(|| "Unknown".to_owned()),
                });
            }
        }
        Ok(deployments)
    }
}
