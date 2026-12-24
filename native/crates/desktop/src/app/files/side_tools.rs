//! Reads and writes of the Files panel's Dependencies and Pull request tabs.

use std::path::Path;
use std::sync::Arc;

use dawsha_devops::cli::Tools;
use dawsha_devops::flow::{run_pr_flow, ActionResult, FlowReply, Overview, PrRequest};
use dawsha_devops::prflow::{failed_checks, feedback_message, MergeMethod};
use dawsha_devops::real::RealCli;
use dawsha_services::deps_outdated::OutdatedPackage;
use iced::Task;

use crate::app::{App, Msg};
use crate::files_ui::{FilesBottomPanel, FilesMsg, ToolTabMsg as T};

fn wrap(message: T) -> Msg {
    Msg::Files(FilesMsg::ToolTab(message))
}

fn flow(request: &PrRequest) -> FlowReply {
    let gh_override = std::env::var("DAWSHA_GH_COMMAND").ok();
    run_pr_flow(&Tools::new(&RealCli, gh_override.as_deref()), request)
}

fn action(reply: FlowReply) -> ActionResult {
    match reply {
        FlowReply::Action(action) => action,
        FlowReply::Overview(_) => ActionResult::Refused {
            error: "Dawsha could not finish that.".to_string(),
        },
    }
}

/// Reads what the open tab needs, the first time it shows for a folder.
pub(super) fn ensure(app: &mut App) -> Task<Msg> {
    if !app.files.bottom_panel_open {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    match app.files.bottom_panel {
        FilesBottomPanel::Dependencies
            if app.files.deps.projects.is_none() && !app.files.deps.looking =>
        {
            app.files.deps.looking = true;
            crate::work::perform(
                async move {
                    if Path::new(&folder).is_dir() {
                        Ok(dawsha_services::deps_scan::detect_projects_in(Path::new(
                            &folder,
                        )))
                    } else {
                        Err("The project folder is unavailable.".to_string())
                    }
                },
                |found| wrap(T::Found(found)),
            )
        }
        FilesBottomPanel::PullRequest
            if app.files.pr.overview.is_none() && !app.files.pr.reading =>
        {
            read(app)
        }
        _ => Task::none(),
    }
}

fn read(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.pr.reading = true;
    crate::work::perform(
        async move {
            match flow(&PrRequest::Overview { folder }) {
                FlowReply::Overview(overview) => *overview,
                FlowReply::Action(_) => Overview::Failed {
                    message: "Dawsha could not read the pull request.".to_string(),
                },
            }
        },
        |overview| wrap(T::Overview(overview)),
    )
}

/// The packages of the shown project with these names.
pub fn packages(app: &App, names: &[String]) -> Vec<OutdatedPackage> {
    app.files
        .deps
        .results
        .get(&app.files.deps.project)
        .map(|checked| {
            checked
                .packages
                .iter()
                .filter(|package| names.contains(&package.name))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn update(app: &mut App, message: T) -> Task<Msg> {
    let folder = app.files.folder.clone();
    match message {
        T::Found(found) => {
            app.files.deps.looking = false;
            match found {
                Ok(projects) => {
                    app.files.deps.project = projects
                        .first()
                        .map(|project| project.id.clone())
                        .unwrap_or_default();
                    app.files.deps.projects = Some(projects);
                }
                Err(error) => {
                    app.files.deps.projects = Some(Vec::new());
                    app.files.deps.error = Some(error);
                }
            }
        }
        T::Project(id) => {
            app.files.deps.project = id;
            app.files.deps.picked.clear();
            app.files.deps.error = None;
        }
        T::Filter(filter) => app.files.deps.filter = filter,
        T::Pick(name) => {
            if !app.files.deps.picked.remove(&name) {
                app.files.deps.picked.insert(name);
            }
        }
        T::Check => {
            let deps = &mut app.files.deps;
            let Some(folder) = folder.filter(|_| !deps.checking && !deps.updating) else {
                return Task::none();
            };
            deps.checking = true;
            deps.error = None;
            let id = deps.project.clone();
            let runtime = Arc::clone(&app.services.runtime);
            let result_id = id.clone();
            return crate::work::perform(
                async move { runtime.check(&folder, &id) },
                move |result| wrap(T::Checked(result_id, result)),
            );
        }
        T::Checked(id, result) => {
            app.files.deps.checking = false;
            match result {
                Ok(checked) => {
                    app.files.deps.results.insert(id, checked);
                    app.files.deps.picked.clear();
                }
                Err(error) => app.files.deps.error = Some(error),
            }
        }
        T::Ask(names) => {
            if !app.files.deps.updating && !app.files.deps.checking && !names.is_empty() {
                app.files.deps.ask = Some(names);
            }
        }
        T::Confirm(yes) => {
            let Some(names) = app.files.deps.ask.take().filter(|_| yes) else {
                return Task::none();
            };
            let targets: Vec<_> = packages(app, &names)
                .into_iter()
                .map(|package| dawsha_services::deps_outdated::UpdateTarget {
                    name: package.name,
                    version: package.latest,
                })
                .collect();
            let Some(folder) = folder.filter(|_| !targets.is_empty()) else {
                return Task::none();
            };
            app.files.deps.updating = true;
            app.files.deps.output = None;
            let id = app.files.deps.project.clone();
            let runtime = Arc::clone(&app.services.runtime);
            let result_id = id.clone();
            return crate::work::perform(
                async move { runtime.update(&folder, &id, &targets) },
                move |result| wrap(T::Updated(result_id, result)),
            );
        }
        T::Updated(id, result) => {
            app.files.deps.updating = false;
            app.files.deps.output = Some(match result {
                Ok(lines) => {
                    app.files.deps.results.remove(&id);
                    app.files.deps.picked.clear();
                    (true, lines.join("\n"))
                }
                Err(error) => (false, error),
            });
        }
        T::Read => {
            if !app.files.pr.reading {
                app.files.pr.notice = None;
                return read(app);
            }
        }
        T::Overview(overview) => {
            app.files.pr.reading = false;
            if let Overview::Ready {
                branch, pr: None, ..
            } = &overview
            {
                if app.files.pr.title.is_empty() {
                    app.files.pr.title = human_branch(branch);
                }
            }
            app.files.pr.overview = Some(overview);
        }
        T::Title(title) => app.files.pr.title = title.chars().take(256).collect(),
        T::Body(body) => app.files.pr.body = body,
        T::Base(base) => app.files.pr.base = base,
        T::Draft(draft) => app.files.pr.draft = draft,
        T::Create => {
            let pr = &mut app.files.pr;
            let Some(folder) = folder.filter(|_| !pr.busy) else {
                return Task::none();
            };
            if let Some(problem) = dawsha_devops::pr::title_problem(&pr.title) {
                pr.notice = Some(problem.to_string());
                return Task::none();
            }
            pr.busy = true;
            pr.notice = Some("Opening a pull request\u{2026}".to_string());
            let request = PrRequest::Create {
                folder,
                title: pr.title.trim().to_string(),
                body: pr.body.clone(),
                base: pr.base.trim().to_string(),
                draft: pr.draft,
            };
            return crate::work::perform(async move { action(flow(&request)) }, |result| {
                wrap(T::Created(result))
            });
        }
        T::Created(result) => {
            app.files.pr.busy = false;
            match result {
                ActionResult::Done { message, .. } => {
                    app.files.pr = Default::default();
                    app.files.pr.notice = Some(message);
                    return read(app);
                }
                ActionResult::Refused { error } => app.files.pr.notice = Some(error),
            }
        }
        T::Method(method) => app.files.pr.method = Some(method),
        T::Merge => app.files.pr.confirm_merge = true,
        T::MergeConfirm(yes) => {
            let pr = &mut app.files.pr;
            pr.confirm_merge = false;
            let Some(Overview::Ready { pr: Some(info), .. }) = &pr.overview else {
                return Task::none();
            };
            let Some(folder) = folder.filter(|_| yes && !pr.busy) else {
                return Task::none();
            };
            let request = PrRequest::Merge {
                folder,
                number: info.number,
                head_sha: info.head_sha.clone(),
                method: pr.method.unwrap_or(MergeMethod::Squash),
            };
            pr.busy = true;
            return crate::work::perform(
                async move {
                    match action(flow(&request)) {
                        ActionResult::Done { message, .. } => Ok(message),
                        ActionResult::Refused { error } => Err(error),
                    }
                },
                |result| wrap(T::Merged(result)),
            );
        }
        T::Merged(result) => {
            app.files.pr.busy = false;
            app.files.pr.notice = Some(result.unwrap_or_else(|error| error));
            return read(app);
        }
        T::Open(url) => {
            if url.starts_with("https://") {
                if let Err(error) = crate::external::open_web_url(&url) {
                    app.files.pr.notice = Some(error);
                }
            }
        }
        T::OpenComment(path, line) => {
            // The path comes from the provider: only a plain path inside the project is opened.
            if Path::new(&path)
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                let line = usize::try_from(line).ok();
                return super::explorer::open(app, &path, line);
            }
        }
        T::SendMenu(open) => app.files.pr_send_menu = open.then_some(app.cursor_position),
        T::Send(target) => send(app, target),
        T::TabsMenu(hidden) => {
            app.files.tabs_menu = (!hidden.is_empty()).then_some((app.cursor_position, hidden));
        }
    }
    Task::none()
}

fn send(app: &mut App, target: Option<dawsha_core::ids::SessionId>) {
    app.files.pr_send_menu = None;
    let Some(Overview::Ready {
        pr: Some(info),
        checks,
        comments,
        ..
    }) = &app.files.pr.overview
    else {
        return;
    };
    let body = feedback_message(info.number, &info.title, comments, &failed_checks(checks));
    let live = super::review::live_sessions(app);
    let session = match (target, live.as_slice()) {
        (Some(session), _) => session,
        (None, []) => {
            app.files.pr.notice = Some("Open a session to send the feedback to.".to_string());
            return;
        }
        (None, [only]) => only.session,
        (None, _) => {
            app.files.pr_send_menu = Some(app.cursor_position);
            return;
        }
    };
    let Some(index) = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == session)
    else {
        app.files.pr.notice = Some("That session is not open any more.".to_string());
        return;
    };
    app.files.pr.notice = Some(
        match crate::app::pr_watch::insert_into_pane(app, index, &body) {
            Ok(name) => format!("Added the feedback to {name}. Press Enter there to send."),
            Err(error) => error,
        },
    );
}

/// A pull request title read from the branch name.
fn human_branch(branch: &str) -> String {
    let last = branch.rsplit('/').next().unwrap_or(branch);
    let words = last.replace(['-', '_'], " ");
    let mut chars = words.trim().chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
