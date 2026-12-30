//! What the Orchestrator's screens need from the window: the runs they read, the looks at a folder and the
//! branch off the window's thread, the keyboard, and the notice of a question. The engine does the work.

use super::{App, Msg};
use crate::model_list::kind_of;
use crate::orch::screen::{Confirm, Msg as Ui, Pick, SetupForm};
use crate::orch::words;
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_orchestrator::{Action, Run};
use iced::Task;
use std::sync::Arc;

/// The models a new run starts with: a quick one for small tasks, the strongest only for hard ones.
const PLANNER: &str = "opus";
const SMALL: &str = "haiku";
const HARD: &str = "fable";

impl App {
    /// The runs the screens read.
    pub fn orch_runs(&self) -> &[Arc<Run>] {
        if self.orch.example.is_empty() {
            &self.orchestrator.runs
        } else {
            &self.orch.example
        }
    }

    pub fn orch_run(&self, id: &str) -> Option<&Run> {
        self.orch_runs()
            .iter()
            .map(Arc::as_ref)
            .find(|run| run.id == id)
    }

    /// The open runs that wait for the person's answer, with what each one asks.
    pub(crate) fn orch_asks(&self) -> impl Iterator<Item = (&Run, &str)> {
        self.orch_runs()
            .iter()
            .filter(|run| run.is_open())
            .filter_map(|run| {
                let question = run.asks_person()?;
                Some((run.as_ref(), question.text.as_str()))
            })
    }

    /// In an example, the open panes stand in: the first for the Orchestrator, the next for the tasks that run.
    fn example_pane(&self, run: &str, task: Option<&str>) -> Option<u64> {
        let run = self.orch_run(run)?;
        let at = match task {
            None => 0,
            Some(task) => {
                1 + run
                    .tasks
                    .iter()
                    .filter(|t| runs(t))
                    .position(|t| t.id == task)?
            }
        };
        self.panes.get(at).map(|pane| pane.snapshot.session.0)
    }

    /// The run of the Work tab: the focused session's own, else the newest of its project.
    pub(crate) fn orch_run_here(&self) -> Option<&Run> {
        let pane = self.panes.get(self.focused)?;
        self.orch_run_of(pane.snapshot.session.0).or_else(|| {
            let folder = &pane.launch.as_ref()?.cwd;
            self.orch_runs()
                .iter()
                .rev()
                .map(Arc::as_ref)
                .find(|run| crate::recent::same(&run.project, folder))
        })
    }

    /// The run whose own session or task session this is.
    pub fn orch_run_of(&self, session: u64) -> Option<&Run> {
        if self.orch_runs().is_empty() {
            return None;
        }
        if !self.orch.example.is_empty() {
            return self.orch_runs().iter().map(Arc::as_ref).find(|run| {
                self.orch_session(&run.id, None) == Some(session)
                    || run
                        .tasks
                        .iter()
                        .any(|t| self.orch_session(&run.id, Some(&t.id)) == Some(session))
            });
        }
        if let Some(place) = self.orchestrator.run_of(SessionId(session)) {
            return Some(place.run);
        }
        None
    }

    /// The run whose plan and talk stand in the pane of `session` instead of its terminal: the Orchestrator's own
    /// session, while the pane shows Chat.
    pub fn orch_page_of(&self, session: u64) -> Option<&Run> {
        let run = self.orch_run_of(session)?;
        let own = self.orch_session(&run.id, None) == Some(session);
        let chat = !self.orch.example.is_empty() || self.chat.shown(SessionId(session));
        (own && chat).then_some(run)
    }

    /// Whether the page of `run` is in front of the person now, in its own pane.
    pub fn orch_page_on_screen(&self, run: &str) -> bool {
        self.orch_session(run, None)
            .is_some_and(|session| self.chat_on_screen(SessionId(session)))
    }

    /// The Orchestrator's session of `run`, when it shows a question of its agent, such as a permission.
    pub(crate) fn orch_terminal_asks(&self, run: &str) -> Option<u64> {
        if !self.orch.example.is_empty() {
            return None;
        }
        self.orch_session(run, None)
            .filter(|session| super::orchestrator::launch::asks(self, SessionId(*session)))
    }

    /// The open pane's session of a task, or of the Orchestrator itself when no task is named.
    pub fn orch_session(&self, run: &str, task: Option<&str>) -> Option<u64> {
        if !self.orch.example.is_empty() {
            return self.example_pane(run, task);
        }
        let id = self.orchestrator.session_of(run, task)?.0;
        self.panes
            .iter()
            .any(|p| p.snapshot.session.0 == id)
            .then_some(id)
    }

    pub fn orch_rules(&self, project: &str) -> Vec<String> {
        if self.orch.example.is_empty() {
            self.orchestrator.rules(project).to_vec()
        } else {
            self.orch.example_rules.clone()
        }
    }

    /// The name a session of the Orchestrator goes by on every screen; none for any other session.
    pub fn orch_name(&self, session: u64) -> Option<String> {
        let run = self.orch_run_of(session)?;
        if self.orch_session(&run.id, None) == Some(session) {
            return Some(words::run_tab(run));
        }
        run.tasks
            .iter()
            .find(|t| self.orch_session(&run.id, Some(&t.id)) == Some(session))
            .map(|t| words::cut(&t.title, words::NAME_SHOWN))
    }
}

/// Leaving for another page closes the Orchestrator's.
pub(super) fn leave(app: &mut App) {
    app.orch.open = None;
    app.orch.morning = None;
}

pub(super) fn update(app: &mut App, message: Ui) -> Task<Msg> {
    let mut after = Task::none();
    match &message {
        Ui::SetupOpen(folder) => return open_setup(app, folder.clone()),
        Ui::OpenSession(session) => return open_session(app, *session),
        Ui::Example(kind) => return example(app, kind),
        Ui::Menu(Pick::Setup(_)) => after = super::chat_box::read_models(app),
        Ui::ChangePlan | Ui::Change(..) => {
            after = iced::widget::operation::focus(crate::orch::COMPOSER_ID);
        }
        Ui::Write => after = iced::widget::operation::focus(crate::orch::ANSWER_ID),
        Ui::Review(id) => after = read_review(app, id),
        Ui::Attach => return pick_file(),
        // The new run shows in its own session.
        Ui::SetupStart => leave(app),
        Ui::Confirmed => {
            if let Some(Confirm::PullRequest { run }) = &app.orch.confirm {
                after = open_pull_request(app, run);
            }
        }
        Ui::Open(_) | Ui::OpenTask(..) | Ui::Morning(_) => {
            app.show_settings = false;
            if !super::sessions::is_sessions(app.layout) {
                after = super::update(app, Msg::SetLayout(super::Layout::Grid));
            }
        }
        _ => {}
    }
    let actions = app.orch.apply(message);
    let mut tasks = vec![after];
    for action in actions {
        tasks.push(send(app, action));
    }
    Task::batch(tasks)
}

/// Hands an action to the engine. An example run is only looked at.
fn send(app: &mut App, action: Action) -> Task<Msg> {
    if !app.orch.example.is_empty() {
        return Task::none();
    }
    super::orchestrator::update(app, super::orchestrator::OrchestratorMsg::Do(action))
}

fn read_review(app: &App, id: &str) -> Task<Msg> {
    let Some(run) = app.orch_run(id) else {
        return Task::none();
    };
    let (id, project) = (run.id.clone(), run.project.clone());
    let (base, branch) = (run.base.clone(), run.branch.clone());
    crate::work::perform(
        async move { crate::orch::review::changes(&project, base.as_deref(), &branch) },
        move |result| Msg::OrchUi(Ui::Reviewed(id.clone(), result)),
    )
}

/// The installed agents' model `wanted` names, or their first one.
fn model_for(app: &App, wanted: &str) -> dawsha_models::Model {
    let models: Vec<_> = app
        .models
        .now()
        .models
        .into_iter()
        .filter(|m| super::start_chat::installed(app, kind_of(m.maker)))
        .collect();
    models
        .iter()
        .find(|m| m.id == wanted)
        .or(models.first())
        .cloned()
        .unwrap_or_else(|| crate::model_list::as_set(dawsha_models::Maker::Claude))
}

pub(super) fn open_setup(app: &mut App, folder: String) -> Task<Msg> {
    app.sidebar.menu = None;
    // Said before a goal is written, not after.
    if app.orchestrator.has_open_run(&folder) {
        app.status = super::orchestrator::BUSY.into();
        return Task::none();
    }
    let has_agent = [Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .any(|kind| super::start_chat::installed(app, kind));
    let mut form = SetupForm::new(folder.clone(), model_for(app, PLANNER));
    form.small = model_for(app, SMALL);
    form.hard = model_for(app, HARD);
    form.has_agent = has_agent;
    app.orch.menu = None;
    app.orch.setup = Some(form);
    let saved = app.settings.run_commands.clone();
    let picked = project_checks(app, &folder);
    let project = folder.clone();
    let look = crate::work::perform(
        async move { look_at(&folder, &saved, &picked) },
        move |(state, checks)| Msg::OrchUi(Ui::SetupProbed(project.clone(), state, checks)),
    );
    Task::batch([
        look,
        super::start_flow::check_agents(app),
        super::chat_box::read_models(app),
        iced::widget::operation::focus(crate::orch::GOAL_ID),
    ])
}

/// The checks the person picked for the project in `folder`.
fn project_checks(app: &App, folder: &str) -> Vec<String> {
    super::sidebar::projects(app)
        .into_iter()
        .find(|p| crate::recent::same(&p.folder, folder))
        .and_then(|p| app.settings.turn_checks.get(&p.id))
        .map(|config| config.command_ids.clone())
        .unwrap_or_default()
}

/// Whether a run can start in `folder`, and the checks found there with the picked ones on.
fn look_at(
    folder: &str,
    saved: &[dawsha_services::run_commands::RunOverride],
    picked: &[String],
) -> (Result<(), String>, Vec<(String, bool)>) {
    if !dawsha_core::local_path::is_local(std::path::Path::new(folder)) {
        return (
            Err("Network and device paths are not used.".to_owned()),
            Vec::new(),
        );
    }
    let probe = dawsha_workspace::probe_repo(folder);
    let state = if !probe.is_repo {
        Err("This project is not a git repository. An Orchestrator needs one.".to_owned())
    } else if !probe.has_commits {
        Err("This repository has no commits yet. Commit once, then start.".to_owned())
    } else {
        Ok(())
    };
    (state, checks_of(folder, saved, picked))
}

fn checks_of(
    folder: &str,
    saved: &[dawsha_services::run_commands::RunOverride],
    picked: &[String],
) -> Vec<(String, bool)> {
    const SHOWN: usize = 8;
    let Ok(commands) = super::turns::checks::commands_of(folder, saved) else {
        return Vec::new();
    };
    let named: Vec<_> = commands
        .into_iter()
        .filter(|c| picked.contains(&c.id) || usual_check(&c.name))
        .take(SHOWN)
        .collect();
    named
        .into_iter()
        .map(|c| {
            let on = if picked.is_empty() {
                !c.name.to_lowercase().contains("lint")
            } else {
                picked.contains(&c.id)
            };
            (c.name, on)
        })
        .collect()
}

fn usual_check(name: &str) -> bool {
    let name = name.to_lowercase();
    ["build", "test", "lint", "check", "clippy", "typecheck"]
        .iter()
        .any(|word| name.contains(word))
}

/// Says each new question of a run once, through the notifications the sessions use.
pub(super) fn notice_questions(app: &mut App) -> Task<Msg> {
    let asked: Vec<(String, String, Option<u64>)> = app
        .orch_runs()
        .iter()
        .filter_map(|run| {
            let (id, line) = words::ask_line(run)?;
            let session = app.orch_session(&run.id, None);
            Some((format!("{}:{id}", run.id), line, session))
        })
        .collect();
    cheer_finished(app);
    let mut tasks = Vec::new();
    for (id, line, session) in asked {
        if app.orch.newly_asked(&id) {
            super::pip_life::called(app);
            tasks.push(super::notify::say(app, line, session));
        }
    }
    Task::batch(tasks)
}

impl App {
    /// A pane's name on the screens: the Orchestrator's and its tasks' own, else the pane's.
    pub fn shown_name<'a>(&self, pane: &'a crate::pane::Pane) -> std::borrow::Cow<'a, str> {
        if self.orch_runs().is_empty() {
            return pane.name.as_str().into();
        }
        match self.orch_name(pane.snapshot.session.0) {
            Some(name) => name.into(),
            None => pane.name.as_str().into(),
        }
    }
}

/// Goes to a session of the Orchestrator; its own session brings the Work tab with it.
fn open_session(app: &mut App, session: u64) -> Task<Msg> {
    leave(app);
    let own = app
        .orch_run_of(session)
        .is_some_and(|run| app.orch_session(&run.id, None) == Some(session));
    let shown = super::update(app, Msg::Sidebar(super::sidebar::SidebarMsg::Open(session)));
    if !own {
        return shown;
    }
    let tab = super::sessions::show_side(app, crate::sessions_prefs::SideTab::Work);
    Task::batch([shown, tab])
}

/// Sets up the made-up run of `kind` and the screen it belongs on.
fn example(app: &mut App, kind: &str) -> Task<Msg> {
    let project = app
        .settings
        .folder
        .clone()
        .or_else(|| app.settings.project_folders().into_iter().next())
        .unwrap_or_default();
    let now = crate::services::now_millis();
    let state = match kind {
        "stop" | "task" => "main",
        "end" => "main",
        "sessions" => "main",
        "setup" | "inbox" => "empty",
        other => other,
    };
    app.orch.example_rules = crate::orch::example::rules();
    app.orch.example = crate::orch::example::run(state, &project, now)
        .into_iter()
        .map(Arc::new)
        .collect();
    let Some(run) = app.orch.example.first().map(|run| run.id.clone()) else {
        if kind == "setup" {
            let task = open_setup(app, project);
            if let Some(form) = &mut app.orch.setup {
                form.goal = iced::widget::text_editor::Content::with_text(
                    "Build the loyalty card end to end, with tests and Arabic messages.",
                );
            }
            return task;
        }
        if kind == "inbox" {
            app.factory.tab = super::factory::Tab::Inbox;
            // The made-up list stands in place of what would be gathered.
            app.factory.made_up_inbox = true;
            app.inbox = crate::orch::example::inbox(&project);
            return super::update(app, Msg::SetLayout(super::Layout::Orchestrator));
        }
        app.orch.open = Some("empty".to_owned());
        return Task::none();
    };
    let lock = "lock".to_owned();
    match kind {
        "sessions" => {
            let focused = app.focused;
            if let Some(pane) = app.panes.get_mut(focused) {
                pane.mine.side = Some(crate::sessions_prefs::SideTab::Work);
            }
            app.panel.open = true;
        }
        "morning" => app.orch.morning = Some(run),
        "line" | "broke" | "weeds" => {
            app.factory.tab = match kind {
                "weeds" => super::factory::Tab::Night,
                _ => super::factory::Tab::Running,
            };
            app.factory.broke = kind == "broke";
            return super::update(app, Msg::SetLayout(super::Layout::Orchestrator));
        }
        "task" => {
            app.orch.task = Some((run.clone(), lock));
            app.orch.open = Some(run);
        }
        "stop" => {
            app.orch.task = Some((run.clone(), lock.clone()));
            app.orch.open = Some(run.clone());
            app.orch.confirm = Some(Confirm::StopTask { run, task: lock });
        }
        "end" => {
            app.orch.open = Some(run.clone());
            app.orch.confirm = Some(Confirm::End { run });
        }
        _ => app.orch.open = Some(run),
    }
    Task::none()
}

/// Pip cheers a run once, when it has just finished.
fn cheer_finished(app: &mut App) {
    const FRESH: i64 = 60_000;
    let now = crate::services::now_millis();
    let ended: Vec<(String, String)> = app
        .orch_runs()
        .iter()
        .filter(|run| run.state == dawsha_orchestrator::RunState::Done)
        .filter(|run| run.ended.is_some_and(|at| now - at < FRESH))
        .map(|run| (run.id.clone(), words::cut(&run.goal, words::NAME_SHOWN)))
        .collect();
    for (id, name) in ended {
        if app.orch.newly_asked(&format!("{id}:done")) {
            super::pip_life::happened(app, crate::pip_life::PipEvent::Mission { name });
        }
    }
}

/// A file to name in the message; it is checked, never read.
fn pick_file() -> Task<Msg> {
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Attach a file")
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            super::chat::check_file_attachment(file.path()).map(|found| Some(found.path))
        },
        |result| Msg::OrchUi(Ui::Attached(result)),
    )
}

/// Pushes the run's branch and opens the pull request, off the window's thread.
fn open_pull_request(app: &App, id: &str) -> Task<Msg> {
    let Some(run) = app.orch_run(id) else {
        return Task::none();
    };
    let id = run.id.clone();
    if !app.orch.example.is_empty() {
        let refused = Err("An example run has no branch to push.".to_owned());
        return Task::done(Msg::OrchUi(Ui::PrOpened(id, refused)));
    }
    let (project, branch) = (run.project.clone(), run.branch.clone());
    let title = words::cut(&run.goal, 70);
    let body = pr_body(run);
    crate::work::perform(
        async move { crate::orch::pull_request::open(&project, &branch, &title, &body) },
        move |result| Msg::OrchUi(Ui::PrOpened(id.clone(), result)),
    )
}

fn pr_body(run: &Run) -> String {
    let done: String = run
        .tasks
        .iter()
        .filter(|task| task.state == dawsha_orchestrator::TaskState::Done)
        .take(words::MAX_LISTED)
        .map(|task| format!("- {}\n", words::cut(&task.title, words::GOAL_SHOWN)))
        .collect();
    format!("{}\n\n{done}", words::cut(&run.goal, 2000))
}

fn runs(task: &dawsha_orchestrator::Task) -> bool {
    use dawsha_orchestrator::TaskState;
    matches!(
        task.state,
        TaskState::Working | TaskState::Checking | TaskState::Limited { .. }
    )
}
