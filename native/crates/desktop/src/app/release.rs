//! The Releases tab's messages. Reading, saving and every release step run off the window's thread. A release starts
//! only from [`ReleaseMsg::Confirm`], which only the dialog sends.

use super::app_tools::{release_answer, release_status_of};
use super::pr_watch::{insert_into_pane, merge_command_of};
use super::{App, Layout, Msg};
use crate::release_load::{self, with_github};
use crate::release_store::{self as store, Project, Saved};
use crate::release_ui::{resumed, AgentAsk, Ask, ReleaseMsg as Rm, Want};
use crate::services::now_millis;
use crate::work_ui::WorkMode;
use dawsha_devops::release_run::{advance, Advance, Run, Step};
use dawsha_devops::watch_text::fix_ci_message;
use iced::widget::text_editor;
use iced::Task;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(30);
const SAVE_AFTER: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_secs(20);
const FIX_MAX: usize = 9_000;

fn done(message: Rm) -> Msg {
    Msg::Releases(message)
}

fn data() -> Option<PathBuf> {
    crate::bridge::user_data_dir()
}

/// The tab came on screen.
pub(super) fn show(app: &mut App) -> Task<Msg> {
    if app.releases.project.is_none() {
        let folders = app.settings.project_folders();
        let current = app.settings.folder.clone();
        app.releases.project = current
            .filter(|folder| folders.contains(folder))
            .or_else(|| folders.first().cloned());
        refill(app);
    }
    Task::batch([stored(app), read(app)])
}

/// Loads the kept drafts and runs once. Nothing that was running goes on by itself.
pub(super) fn stored(app: &App) -> Task<Msg> {
    let Some(path) = data().map(|folder| store::path(&folder)) else {
        return Task::none();
    };
    if app.releases.saved.is_some() {
        return Task::none();
    }
    crate::work::perform(async move { store::read(&path) }, |saved| {
        done(Rm::Stored(Box::new(saved)))
    })
}

pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let shown = app.layout == Layout::Delivery && app.work.mode == WorkMode::Releases;
    let age = app
        .releases
        .read_at
        .map(|at| now.saturating_duration_since(at));
    let due = |every| age.is_none_or(|age| age >= every);
    let mut tasks = Vec::new();
    if app.releases.dirty && (!shown || due(SAVE_AFTER)) {
        tasks.push(save(app));
    }
    if shown && !app.releases.loading && !app.releases.is_active() && due(EVERY) {
        tasks.push(read(app));
    }
    Task::batch(tasks)
}

fn read(app: &mut App) -> Task<Msg> {
    let (Some(folder), Some(user_data)) = (app.releases.project.clone(), data()) else {
        return Task::none();
    };
    app.releases.request += 1;
    app.releases.loading = true;
    app.releases.read_at = Some(Instant::now());
    let request = app.releases.request;
    let chosen = app.releases.chosen_pull;
    let read_folder = folder.clone();
    crate::work::perform(
        async move { release_load::read(&user_data, &read_folder, chosen) },
        move |load| {
            done(Rm::Loaded {
                request,
                folder,
                load: Box::new(load),
            })
        },
    )
}

/// The next snapshot's place in line, and the snapshot.
fn snapshot(app: &mut App) -> Option<(PathBuf, u64, Saved)> {
    let path = store::path(&data()?);
    let saved = app.releases.saved.clone()?;
    app.releases.order += 1;
    app.releases.dirty = false;
    Some((path, app.releases.order, saved))
}

fn save(app: &mut App) -> Task<Msg> {
    let Some((path, order, saved)) = snapshot(app) else {
        return Task::none();
    };
    crate::work::perform(
        async move { store::write(&path, order, &saved) },
        |written| written,
    )
    .then(|written| match written {
        Ok(()) => Task::none(),
        Err(why) => Task::done(done(Rm::SaveFailed(why))),
    })
}

fn change(app: &mut App, edit: impl FnOnce(&mut Project)) {
    let Some(folder) = app.releases.project.clone() else {
        return;
    };
    if let Some(saved) = app.releases.saved.as_mut() {
        edit(saved.projects.entry(folder).or_default());
    }
}

/// Puts the kept notes, or else a stopped run's, or else the drafted ones, into the editor.
fn refill(app: &mut App) {
    let drafted = app.releases.page().map(|page| page.drafted.clone());
    let kept = app.releases.kept();
    let stopped = kept.run.filter(|run| run.next().is_some());
    let words = kept.notes.or(stopped.map(|run| run.notes)).or(drafted);
    let filled = words.is_some() && app.releases.saved.is_some();
    app.releases.notes_for = app.releases.project.clone().filter(|_| filled);
    let words = words.unwrap_or_default();
    if app.releases.notes.text().trim_end() != words.trim_end() {
        app.releases.notes = text_editor::Content::with_text(&words);
    }
}

fn edit(app: &mut App, action: text_editor::Action) {
    let changes = action.is_edit();
    let full = app.releases.notes.text().len() >= dawsha_devops::release::NOTES_LIMIT;
    if !app.releases.notes_filled()
        || (full && matches!(action, text_editor::Action::Edit(ref e) if adds(e)))
    {
        return;
    }
    app.releases.notes.perform(action);
    if changes {
        let text = app.releases.notes.text();
        change(app, |project| project.notes = Some(text));
        app.releases.dirty = true;
    }
}

fn adds(edit: &text_editor::Edit) -> bool {
    matches!(
        edit,
        text_editor::Edit::Insert(_) | text_editor::Edit::Paste(_) | text_editor::Edit::Enter
    )
}

/// The dialog's question for going on with a run that stopped.
fn resume_ask(app: &App) -> Option<Ask> {
    let folder = app.releases.project.clone()?;
    let mut run = app.releases.kept().run?;
    run.next()?;
    run.failed = None;
    run.wait_until = None;
    let run = resumed(run, &app.releases.notes.text());
    Some(Ask { folder, run })
}

fn press(app: &mut App) {
    if app.releases.is_active() || !app.releases.notes_filled() {
        return;
    }
    let going = app.releases.run().is_some_and(|run| run.next().is_some());
    app.releases.ask = if going {
        resume_ask(app)
    } else {
        app.releases.ready_run().map(|mut ask| {
            let command = merge_command_of(app, &ask.folder);
            let preferred = command.split_whitespace().find_map(|word| match word {
                "--squash" => Some("squash"),
                "--merge" => Some("merge"),
                "--rebase" => Some("rebase"),
                _ => None,
            });
            let allowed = app.releases.page().map(|page| page.methods.clone());
            if let Some(method) = preferred {
                if allowed.is_some_and(|all| all.iter().any(|one| one == method)) {
                    ask.run.method = method.to_owned();
                }
            }
            ask
        })
    };
}

fn confirm(app: &mut App) -> Task<Msg> {
    let Some(ask) = app.releases.ask.take() else {
        return Task::none();
    };
    if app.releases.notes_for.as_ref() != Some(&ask.folder) {
        return Task::none();
    }
    let Some(saved) = app.releases.saved.as_mut() else {
        return Task::none();
    };
    if !app.releases.active.insert(ask.folder.clone()) {
        return Task::none();
    }
    let project = saved.projects.entry(ask.folder.clone()).or_default();
    project.notes = Some(ask.run.notes.clone());
    project.run = Some(ask.run);
    step(app, ask.folder)
}

/// Saves where the run stands, then does its next step.
fn step(app: &mut App, folder: String) -> Task<Msg> {
    let run = app
        .releases
        .saved
        .as_ref()
        .and_then(|saved| saved.project(&folder).run);
    let (Some(run), Some(user_data), Some((path, order, saved))) = (run, data(), snapshot(app))
    else {
        app.releases.active.remove(&folder);
        return Task::none();
    };
    let step_folder = folder.clone();
    crate::work::perform(
        async move {
            store::write(&path, order, &saved)?;
            one_step(&user_data, &step_folder, run)
        },
        move |result| match result {
            Ok((run, how)) => done(Rm::Stepped {
                folder,
                run: Box::new(run),
                how,
            }),
            Err(why) => done(Rm::Stuck { folder, why }),
        },
    )
}

fn one_step(
    user_data: &std::path::Path,
    folder: &str,
    mut run: Run,
) -> Result<(Run, Advance), String> {
    let now = u64::try_from(now_millis()).unwrap_or_default();
    with_github(user_data, folder, |github| {
        if github.repo_name() != run.repo {
            return Err("The project's remote changed since you pressed Release.".to_owned());
        }
        let how = advance(github, &mut run, now);
        Ok((run, how))
    })
    .map_err(|why| why.words)?
}

fn stepped(app: &mut App, folder: String, mut run: Run, how: Advance) -> Task<Msg> {
    let finished = run.next().is_none();
    if finished {
        run.finished_at = u64::try_from(now_millis()).ok();
    }
    let news = super::news::release_news(&folder, &run, now_millis());
    let Some(saved) = app.releases.saved.as_mut() else {
        return Task::none();
    };
    let project = saved.projects.entry(folder.clone()).or_default();
    project.run = Some(run);
    if finished {
        project.finish_draft();
    }
    if let Some(news) = news {
        super::news::tell(app, news);
    }
    let going = app.releases.active.contains(&folder);
    match how {
        Advance::Ran if !finished && going => return step(app, folder),
        Advance::Waiting if going => {
            let saved = save(app);
            let wake = crate::work::perform(
                async move {
                    tokio::time::sleep(POLL).await;
                    folder
                },
                |folder| done(Rm::Wake(folder)),
            );
            return Task::batch([saved, wake]);
        }
        _ => {}
    }
    app.releases.active.remove(&folder);
    let saved = save(app);
    Task::batch([saved, read(app)])
}

/// A step that could not be tried at all stops the run and says why.
fn stuck(app: &mut App, folder: String, why: String) {
    if !app.releases.active.remove(&folder) {
        app.status = why;
        return;
    }
    let run = app
        .releases
        .saved
        .as_mut()
        .and_then(|saved| saved.projects.get_mut(&folder)?.run.as_mut());
    if let Some(run) = run {
        let step = run.next().unwrap_or(Step::Merge);
        run.failed = Some(dawsha_devops::release_run::Failure { step, message: why });
        if let Some(news) = super::news::release_news(&folder, run, now_millis()) {
            super::news::tell(app, news);
        }
    }
}

/// Puts the failed checks into a session of this project, unsent: the person sends it.
fn fix(app: &mut App) -> Task<Msg> {
    let (Some(folder), Some(page)) = (app.releases.project.clone(), app.releases.page()) else {
        return Task::none();
    };
    let Some(number) = page.pull.as_ref().map(|pull| pull.number) else {
        return Task::none();
    };
    let message: String = fix_ci_message(number, &page.failing)
        .chars()
        .take(FIX_MAX)
        .collect();
    let projects = app.settings.project_folders();
    let ours = |index: &usize| {
        let pane = &app.panes[*index];
        let cwd = pane.launch.as_ref().map(|launch| launch.cwd.as_str());
        pane.kind.agent().is_some()
            && !pane.ended()
            && cwd.and_then(|cwd| crate::agent_control::rules::project_for_folder(&projects, cwd))
                == Some(folder.as_str())
    };
    let found = std::iter::once(app.focused)
        .filter(|index| *index < app.panes.len())
        .chain(0..app.panes.len())
        .find(|index| ours(index));
    let Some(index) = found else {
        app.status = "Open a session in this project, then press it again.".to_owned();
        return Task::none();
    };
    match insert_into_pane(app, index, &message) {
        Ok(name) => {
            app.focused = index;
            app.status = format!("Added the failed checks to {name}. Press Enter there to send.");
            if crate::view::pip_walks(app.layout) {
                Task::none()
            } else {
                Task::done(Msg::SetLayout(Layout::Focus))
            }
        }
        Err(refusal) => {
            app.status = refusal;
            Task::none()
        }
    }
}

/// Answers a session once the drafts and the project are read.
fn agent(app: &mut App, ask: Box<AgentAsk>) -> Task<Msg> {
    let Some(user_data) = data() else {
        release_answer(app, &ask.reply, Err("Releases are not available.".into()));
        return Task::none();
    };
    if app.releases.saved.is_none() {
        let path = store::path(&user_data);
        return crate::work::perform(async move { store::read(&path) }, |saved| saved).then(
            move |saved| {
                Task::done(done(Rm::Stored(Box::new(saved))))
                    .chain(Task::done(done(Rm::Agent(ask.clone()))))
            },
        );
    }
    match &ask.want {
        Want::Draft { by, version, notes } => {
            if let Some(saved) = app.releases.saved.as_mut() {
                let project = saved.projects.entry(ask.folder.clone()).or_default();
                project.suggest(by.clone(), version.clone(), notes);
            }
            let said = "Suggested. The person reads it and decides.";
            release_answer(app, &ask.reply, Ok(serde_json::json!({ "note": said })));
            save(app)
        }
        Want::Status => {
            let kept = app.releases.saved.as_ref().map(|s| s.project(&ask.folder));
            let kept = kept.unwrap_or_default();
            let folder = ask.folder.clone();
            crate::work::perform(
                async move { release_load::read(&user_data, &folder, None) },
                |load| load,
            )
            .then(move |load| {
                let answer = release_status_of(&kept, &load);
                Task::done(done(Rm::Answer(ask.reply.clone(), Box::new(answer))))
            })
        }
    }
}

pub(super) fn update(app: &mut App, message: Rm) -> Task<Msg> {
    match message {
        Rm::Stored(saved) => {
            if app.releases.saved.is_none() {
                app.releases.saved = Some(*saved);
                refill(app);
            }
        }
        Rm::Project(folder) => {
            let leaving = if app.releases.dirty {
                save(app)
            } else {
                Task::none()
            };
            app.releases.project = Some(folder);
            app.releases.chosen_pull = None;
            app.releases.show_log = false;
            refill(app);
            return Task::batch([leaving, read(app)]);
        }
        Rm::Refresh => return read(app),
        Rm::Loaded {
            request,
            folder,
            load,
        } => {
            if request == app.releases.request {
                app.releases.loading = false;
                let cost = super::pages::cost_links::read_release(app, &folder);
                let head = (*load)
                    .as_ref()
                    .ok()
                    .and_then(|read| read.page.pull.as_ref());
                if let Some(head) = head.map(|pull| pull.head_sha.clone()) {
                    app.releases.saw(&head, now_millis());
                }
                app.releases.read = Some((folder, *load));
                refill(app);
                return cost;
            }
        }
        Rm::Pull(number) => {
            app.releases.chosen_pull = Some(number);
            return read(app);
        }
        Rm::Version(version) => {
            change(app, |project| project.version = Some(version));
            return save(app);
        }
        Rm::DeleteBranch(on) => {
            change(app, |project| project.delete_branch = on);
            return save(app);
        }
        Rm::Edit(action) => edit(app, action),
        Rm::AcceptVersion => {
            if let Some((_, written)) = app.releases.mismatch() {
                let decided = format!("{}/{written}", app.releases.version());
                change(app, |project| project.accepted = Some(decided));
                return save(app);
            }
        }
        Rm::UseSuggestion => {
            change(app, Project::use_suggestion);
            refill(app);
            return save(app);
        }
        Rm::DismissSuggestion => {
            change(app, |project| project.suggestion = None);
            return save(app);
        }
        Rm::Press => press(app),
        Rm::Cancel => {
            app.releases.ask = None;
            app.releases.forget = None;
        }
        Rm::Confirm => return confirm(app),
        Rm::Stepped { folder, run, how } => return stepped(app, folder, *run, how),
        Rm::Stuck { folder, why } => {
            stuck(app, folder, why);
            return save(app);
        }
        Rm::SaveFailed(why) => app.status = why,
        Rm::Wake(folder) => {
            if app.releases.active.contains(&folder) {
                return step(app, folder);
            }
        }
        Rm::AskForget => {
            let run = app.releases.kept().run;
            // Only a run that stopped before the merge is dropped without asking: nothing went out.
            if run.is_some_and(|run| run.merge_sha.is_some() || run.failed.is_none()) {
                app.releases.forget = app.releases.project.clone();
            } else {
                change(app, |project| project.run = None);
                return save(app);
            }
        }
        Rm::Forget => {
            if app.releases.forget.take().is_some() {
                change(app, |project| project.run = None);
                return save(app);
            }
        }
        Rm::ToggleLog => app.releases.show_log = !app.releases.show_log,
        Rm::Fix => return fix(app),
        Rm::Open(link) => {
            if let Err(error) = crate::external::open_web_url(&link) {
                app.status = error;
            }
        }
        Rm::Agent(ask) => return agent(app, ask),
        Rm::Answer(reply, answer) => release_answer(app, &reply, *answer),
    }
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn app_on(folder: &str, run: Run) -> App {
        let mut app = App::new(None, String::new(), Settings::default());
        let mut saved = Saved::default();
        saved.projects.entry(folder.into()).or_default().run = Some(run);
        app.releases.saved = Some(saved);
        app.releases.project = Some(folder.into());
        app
    }

    #[test]
    fn a_stopped_run_is_asked_about_again_only_with_its_own_notes() {
        let run = Run {
            merge_sha: Some("merged".into()),
            notes: "Kept words.".into(),
            ..Run::default()
        };
        let mut app = app_on("project", run);
        press(&mut app);
        assert!(app.releases.ask.is_none());
        refill(&mut app);
        press(&mut app);
        let asked = app.releases.ask.as_ref().map(|ask| ask.run.notes.as_str());
        assert_eq!(asked, Some("Kept words."));
    }

    #[test]
    fn a_failed_save_leaves_a_running_release_running() {
        let mut app = app_on("project", Run::default());
        app.releases.active.insert("project".into());
        let _ = update(&mut app, Rm::SaveFailed("Disk full.".into()));
        assert!(app.releases.active.contains("project"));
        assert_eq!(app.status, "Disk full.");
    }
}
