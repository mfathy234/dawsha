//! What the Orchestrator's screens remember, what can be pressed on them, and which [`Action`]s a press asks for.

use dawsha_models::Model;
use dawsha_orchestrator::factory::Steps;
use dawsha_orchestrator::{Action, Agent, Run, Setup, When};
use iced::widget::text_editor;
use std::collections::{HashMap, VecDeque};

/// Messages the person typed that the chat still shows.
const KEPT_MESSAGES: usize = 30;
/// Question ids already announced that are remembered.
const KEPT_ASKED: usize = 200;
/// The most files one message carries.
const KEPT_FILES: usize = 8;
const KEPT_PRS: usize = 32;
/// The longest a goal or a typed answer may be.
pub const GOAL_MAX: usize = 4000;

/// Which of the three agents of the start dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Planner,
    Small,
    Hard,
}

/// One of the steps after a task's own checks, as the start dialog offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    TryIt,
    BreakIt,
    Weed,
}

/// The one open agent picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Setup(Slot),
    /// The agent of one task of a run.
    Task(String, String),
}

/// The open question before something is stopped or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    StopTask {
        run: String,
        task: String,
    },
    End {
        run: String,
    },
    RemoveRule {
        project: String,
        text: String,
    },
    Dismiss {
        run: String,
    },
    /// Push the collected branch and open its pull request.
    PullRequest {
        run: String,
    },
}

/// Where the pull request of a run stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pr {
    Opening,
    Open(Option<String>),
    Failed(String),
}

/// The open start dialog.
#[derive(Debug, Clone)]
pub struct SetupForm {
    pub project: String,
    pub goal: text_editor::Content,
    pub planner: Model,
    pub small: Model,
    pub hard: Model,
    /// The checks found in the project, and whether each must pass.
    pub checks: Vec<(String, bool)>,
    pub when: When,
    pub ask: bool,
    /// The steps the person switched on. Weeding only counts with Tonight.
    pub steps: Steps,
    /// None while the folder is being looked at; otherwise why a run cannot start there, when it cannot.
    pub folder: Option<Result<(), String>>,
    /// Whether the version check found any agent.
    pub has_agent: bool,
}

impl SetupForm {
    pub fn new(project: String, model: Model) -> Self {
        Self {
            project,
            goal: text_editor::Content::new(),
            planner: model.clone(),
            small: model.clone(),
            hard: model,
            checks: Vec::new(),
            when: When::Now,
            ask: true,
            steps: Steps {
                try_it: true,
                break_it: true,
                weed: false,
            },
            folder: None,
            has_agent: true,
        }
    }

    /// Whether a step is on as the run would take it: weeding needs the night.
    pub fn step(&self, extra: Extra) -> bool {
        match extra {
            Extra::TryIt => self.steps.try_it,
            Extra::BreakIt => self.steps.break_it,
            Extra::Weed => self.steps.weed && self.when == When::Tonight,
        }
    }

    pub fn model(&self, slot: Slot) -> &Model {
        match slot {
            Slot::Planner => &self.planner,
            Slot::Small => &self.small,
            Slot::Hard => &self.hard,
        }
    }

    /// Why Start cannot be pressed, in plain words; none when it can.
    pub fn blocked(&self) -> Option<String> {
        if !self.has_agent {
            return Some("No agent is installed. Install one in Settings, then Agents.".to_owned());
        }
        match &self.folder {
            None => Some("Looking at the project…".to_owned()),
            Some(Err(why)) => Some(why.clone()),
            Some(Ok(())) if self.goal.text().trim().is_empty() => {
                Some("Say what should be finished at the end.".to_owned())
            }
            Some(Ok(())) if self.goal.text().trim().chars().count() > GOAL_MAX => {
                Some(format!("The goal is longer than {GOAL_MAX} characters."))
            }
            Some(Ok(())) => None,
        }
    }

    pub fn setup(&self) -> Option<Setup> {
        if self.blocked().is_some() {
            return None;
        }
        Some(Setup {
            project: self.project.clone(),
            goal: self.goal.text().trim().to_owned(),
            planner: agent_of(&self.planner),
            small: agent_of(&self.small),
            hard: agent_of(&self.hard),
            checks: self
                .checks
                .iter()
                .filter(|(_, on)| *on)
                .map(|(name, _)| name.clone())
                .collect(),
            when: self.when,
            ask: self.ask,
            steps: Steps {
                weed: self.step(Extra::Weed),
                ..self.steps
            },
        })
    }
}

/// The saved agent of a model of the list.
pub fn agent_of(model: &Model) -> Agent {
    let kind = match model.maker {
        dawsha_models::Maker::Claude => "claude",
        dawsha_models::Maker::Codex => "codex",
        dawsha_models::Maker::Antigravity => "agy",
        dawsha_models::Maker::Local => "local",
    };
    Agent {
        kind: kind.to_owned(),
        model: (!model.id.is_empty()).then(|| model.id.clone()),
    }
}

/// Everything the screens remember. None of it is saved.
#[derive(Debug, Clone)]
pub struct Screen {
    pub setup: Option<SetupForm>,
    /// The run whose page fills the main area, when it has no session of its own to show it.
    pub open: Option<String>,
    /// The run whose morning report is shown.
    pub morning: Option<String>,
    /// The task the Work tab shows alone: run and task.
    pub task: Option<(String, String)>,
    pub menu: Option<Pick>,
    pub confirm: Option<Confirm>,
    pub draft: String,
    /// The person's own answer while it is typed.
    pub own: Option<String>,
    pub remember: bool,
    pub finished_open: bool,
    pub rule_draft: Option<String>,
    /// What was told to each run, oldest first.
    pub sent: VecDeque<(String, String)>,
    /// Files the next message names.
    pub files: Vec<String>,
    pub file_error: Option<String>,
    pub prs: HashMap<String, Pr>,
    /// The collecting branch's changes, when Review is open.
    pub review: Option<Review>,
    /// Runs shown instead of the real ones, for looking at the screens.
    pub example: Vec<std::sync::Arc<Run>>,
    pub example_rules: Vec<String>,
    asked: VecDeque<String>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            setup: None,
            open: None,
            morning: None,
            task: None,
            menu: None,
            confirm: None,
            draft: String::new(),
            own: None,
            remember: true,
            finished_open: false,
            rule_draft: None,
            sent: VecDeque::new(),
            files: Vec::new(),
            file_error: None,
            prs: HashMap::new(),
            review: None,
            example: Vec::new(),
            example_rules: Vec::new(),
            asked: VecDeque::new(),
        }
    }
}

/// The changes of a run's collecting branch.
#[derive(Debug, Clone)]
pub struct Review {
    pub run: String,
    pub result: Option<Result<Vec<ReviewFile>, String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewFile {
    pub path: String,
    pub status: String,
    pub patch: String,
}

/// What can be pressed or typed on the screens.
#[derive(Debug, Clone)]
pub enum Msg {
    /// Open the start dialog for this project folder.
    SetupOpen(String),
    SetupGoal(text_editor::Action),
    SetupModel(Slot, Box<Model>),
    SetupCheck(usize),
    SetupWhen(When),
    SetupAsk(bool),
    SetupStep(Extra, bool),
    SetupStart,
    SetupCancel,
    /// The folder was looked at: whether it can start, and the checks found with those already picked.
    SetupProbed(String, Result<(), String>, Vec<(String, bool)>),
    Open(String),
    Morning(String),
    Leave,
    /// Open a run's page with this task in the Work tab.
    OpenTask(String, String),
    /// Show this task in the Work tab, or all work.
    ShowTask(String, Option<String>),
    Menu(Pick),
    SetAgent {
        run: String,
        task: String,
        agent: Agent,
    },
    /// The run, and the revision of the plan it was read with.
    Approve(String, u64),
    /// Put the keyboard in the message box.
    ChangePlan,
    /// Open the page with a change to this task started in the message box.
    Change(String, String),
    Draft(String),
    Send(String),
    Answer {
        run: String,
        question: String,
        answer: String,
        allowed: Option<bool>,
    },
    Write,
    OwnText(String),
    SendOwn {
        run: String,
        question: String,
    },
    Remember(bool),
    Pause(String),
    Resume(String),
    Ask(Confirm),
    Confirmed,
    Cancel,
    Retry {
        run: String,
        task: String,
    },
    /// Give a task to another agent and do it again.
    GiveTo {
        run: String,
        task: String,
        agent: Agent,
    },
    ToggleFinished,
    AddRule,
    RuleText(String),
    SaveRule(String),
    Review(String),
    Reviewed(String, Result<Vec<ReviewFile>, String>),
    ReviewClose,
    /// Go to a task's or the Orchestrator's session.
    OpenSession(u64),
    /// Pick a file to name in the message.
    Attach,
    Attached(Result<Option<String>, String>),
    Detach(String),
    PrOpened(String, Result<Option<String>, String>),
    /// Show a made-up run in this state.
    Example(String),
}

impl Screen {
    /// Closes everything the keyboard's Escape may close. Returns whether something was open.
    pub fn dismiss(&self) -> Option<Msg> {
        if self.confirm.is_some() {
            Some(Msg::Cancel)
        } else if self.review.is_some() {
            Some(Msg::ReviewClose)
        } else if self.setup.is_some() {
            Some(Msg::SetupCancel)
        } else {
            None
        }
    }

    /// Whether this question has not been announced yet; it is remembered.
    pub fn newly_asked(&mut self, id: &str) -> bool {
        if self.asked.iter().any(|seen| seen == id) {
            return false;
        }
        self.asked.push_back(id.to_owned());
        if self.asked.len() > KEPT_ASKED {
            self.asked.pop_front();
        }
        true
    }

    fn said(&mut self, run: &str, text: &str) {
        self.sent.push_back((run.to_owned(), text.to_owned()));
        if self.sent.len() > KEPT_MESSAGES {
            self.sent.pop_front();
        }
    }

    /// Takes a press that only changes what is shown, and gives the actions it asks the engine for.
    pub fn apply(&mut self, message: Msg) -> Vec<Action> {
        match message {
            Msg::SetupGoal(action) => {
                if let Some(form) = &mut self.setup {
                    form.goal.perform(action);
                }
            }
            Msg::SetupModel(slot, model) => {
                if let Some(form) = &mut self.setup {
                    match slot {
                        Slot::Planner => form.planner = *model,
                        Slot::Small => form.small = *model,
                        Slot::Hard => form.hard = *model,
                    }
                }
                self.menu = None;
            }
            Msg::SetupCheck(at) => {
                if let Some(check) = self.setup.as_mut().and_then(|f| f.checks.get_mut(at)) {
                    check.1 = !check.1;
                }
            }
            Msg::SetupWhen(when) => {
                if let Some(form) = &mut self.setup {
                    form.when = when;
                }
            }
            Msg::SetupAsk(ask) => {
                if let Some(form) = &mut self.setup {
                    form.ask = ask;
                }
            }
            Msg::SetupStep(extra, on) => {
                if let Some(form) = &mut self.setup {
                    match extra {
                        Extra::TryIt => form.steps.try_it = on,
                        Extra::BreakIt => form.steps.break_it = on,
                        Extra::Weed => form.steps.weed = on,
                    }
                }
            }
            Msg::SetupStart => {
                let setup = self.setup.as_ref().and_then(SetupForm::setup);
                if let Some(setup) = setup {
                    self.setup = None;
                    self.menu = None;
                    return vec![Action::Start(setup)];
                }
            }
            Msg::SetupCancel => {
                self.setup = None;
                self.menu = None;
            }
            Msg::SetupProbed(project, folder, checks) => {
                if let Some(form) = self.setup.as_mut().filter(|f| f.project == project) {
                    form.folder = Some(folder);
                    form.checks = checks;
                }
            }
            Msg::Open(run) => {
                self.open = Some(run);
                self.morning = None;
                self.task = None;
            }
            Msg::Morning(run) => self.morning = Some(run),
            Msg::OpenTask(run, task) => {
                self.task = Some((run.clone(), task));
                self.open = Some(run);
                self.morning = None;
            }
            Msg::Leave => {
                self.open = None;
                self.morning = None;
            }
            Msg::ShowTask(run, task) => self.task = task.map(|task| (run, task)),
            Msg::Menu(pick) => self.menu = (self.menu.as_ref() != Some(&pick)).then_some(pick),
            Msg::SetAgent { run, task, agent } => {
                self.menu = None;
                return vec![Action::SetAgent { run, task, agent }];
            }
            Msg::Approve(run, revision) => return vec![Action::Approve { run, revision }],
            Msg::Draft(text) => self.draft = text,
            Msg::Send(run) => {
                let text = with_files(self.draft.trim(), &self.files);
                if !text.is_empty() {
                    self.draft.clear();
                    self.files.clear();
                    self.said(&run, &text);
                    return vec![Action::Tell { run, text }];
                }
            }
            Msg::Answer {
                run,
                question,
                answer,
                allowed,
            } => {
                self.own = None;
                return vec![Action::Answer {
                    run,
                    question,
                    answer,
                    allowed,
                    remember: self.remember,
                }];
            }
            Msg::Write => self.own = Some(String::new()),
            Msg::OwnText(text) => self.own = Some(text),
            Msg::SendOwn { run, question } => {
                let answer = self.own.as_deref().unwrap_or_default().trim().to_owned();
                if !answer.is_empty() {
                    self.own = None;
                    let allowed = dawsha_orchestrator::questions::yes_no(&answer);
                    return vec![Action::Answer {
                        run,
                        question,
                        answer,
                        allowed,
                        remember: self.remember,
                    }];
                }
            }
            Msg::Remember(on) => self.remember = on,
            Msg::Pause(run) => return vec![Action::Pause { run }],
            Msg::Resume(run) => return vec![Action::Resume { run }],
            Msg::Ask(ask) => self.confirm = Some(ask),
            Msg::Confirmed => {
                let Some(confirm) = self.confirm.take() else {
                    return Vec::new();
                };
                return vec![match confirm {
                    Confirm::StopTask { run, task } => Action::StopTask { run, task },
                    Confirm::End { run } => Action::Stop { run },
                    Confirm::RemoveRule { project, text } => Action::RemoveRule { project, text },
                    Confirm::PullRequest { run } => {
                        if self.prs.len() >= KEPT_PRS {
                            self.prs.clear();
                        }
                        self.prs.insert(run, Pr::Opening);
                        return Vec::new();
                    }
                    Confirm::Dismiss { run } => {
                        self.open = None;
                        self.morning = None;
                        self.task = None;
                        Action::Dismiss { run }
                    }
                }];
            }
            Msg::Cancel => {
                if self.own.is_some() && self.confirm.is_none() {
                    self.own = None;
                } else {
                    self.confirm = None;
                }
            }
            Msg::Retry { run, task } => return vec![Action::Retry { run, task }],
            Msg::GiveTo { run, task, agent } => {
                return vec![
                    Action::SetAgent {
                        run: run.clone(),
                        task: task.clone(),
                        agent,
                    },
                    Action::Retry { run, task },
                ];
            }
            Msg::ToggleFinished => self.finished_open = !self.finished_open,
            Msg::AddRule => {
                self.rule_draft = match self.rule_draft {
                    Some(_) => None,
                    None => Some(String::new()),
                }
            }
            Msg::RuleText(text) => self.rule_draft = Some(text),
            Msg::SaveRule(project) => {
                let text = self
                    .rule_draft
                    .as_deref()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                if !text.is_empty() {
                    self.rule_draft = None;
                    return vec![Action::AddRule { project, text }];
                }
            }
            Msg::ReviewClose => self.review = None,
            Msg::Attached(Ok(Some(path))) => {
                self.file_error = None;
                if self.files.len() < KEPT_FILES && !self.files.contains(&path) {
                    self.files.push(path);
                }
            }
            Msg::Attached(Ok(None)) => {}
            Msg::Attached(Err(error)) => self.file_error = Some(error),
            Msg::Detach(path) => self.files.retain(|file| *file != path),
            Msg::PrOpened(run, result) => {
                let state = match result {
                    Ok(url) => Pr::Open(url),
                    Err(error) => Pr::Failed(error),
                };
                self.prs.insert(run, state);
            }
            Msg::Reviewed(run, result) => {
                if let Some(review) = self.review.as_mut().filter(|r| r.run == run) {
                    review.result = Some(result);
                }
            }
            Msg::Review(run) => self.review = Some(Review { run, result: None }),
            Msg::Change(run, task) => {
                self.open = Some(run);
                self.morning = None;
                self.draft = format!("About {task}: ");
            }
            Msg::SetupOpen(_)
            | Msg::ChangePlan
            | Msg::OpenSession(_)
            | Msg::Example(_)
            | Msg::Attach => {}
        }
        Vec::new()
    }
}

/// The message with the files it names, one a line. Files alone are a message too.
fn with_files(text: &str, files: &[String]) -> String {
    if files.is_empty() {
        return text.to_owned();
    }
    let named: String = files.iter().map(|file| format!("\n- {file}")).collect();
    format!("{text}\n\nAttached files:{named}")
        .trim()
        .to_owned()
}
