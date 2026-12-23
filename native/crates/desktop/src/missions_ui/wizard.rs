//! The New mission form's state: the six steps, what was typed on each, the plan being built and the raw text of the fields
//! whose stored form differs from what the person types. The rules are in `steps`.

use dawsha_missions::planning::{analyze, Inventory};
use dawsha_missions::view::MissionView;
use dawsha_missions::{Autonomy, MissionTask, Plan};
use iced::widget::text_editor;

use super::Editing;

/// The step names, in order.
pub const STEPS: [&str; 6] = [
    "Source",
    "Repositories",
    "Analysis",
    "Milestones",
    "Workers",
    "Review",
];

/// The constraints a new plan starts with, as the Dawsha 1 wizard writes them.
pub const DEFAULT_CONSTRAINTS: &str =
    "Change only the listed files. Preserve existing behavior outside the goal.";

/// Where the Source step imports from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImportMode {
    #[default]
    Document,
    Issue,
    Prior,
}

impl ImportMode {
    /// The value and label of every mode, in the order the list shows them.
    pub const ALL: [(ImportMode, &'static str, &'static str); 3] = [
        (ImportMode::Document, "document", "Document"),
        (
            ImportMode::Issue,
            "issue",
            "GitHub issue or Azure work item",
        ),
        (ImportMode::Prior, "prior", "Previous mission"),
    ];

    /// The value the list sends for this mode.
    pub fn value(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|entry| entry.0 == self)
            .map_or("document", |entry| entry.1)
    }

    /// The mode of a list value.
    pub fn of(value: &str) -> Self {
        Self::ALL
            .iter()
            .find(|entry| entry.1 == value)
            .map_or(Self::Document, |entry| entry.0)
    }
}

/// What the typed text will turn into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Summary {
    Tasks {
        heading: String,
        items: Vec<String>,
        more: usize,
    },
    Problem(String),
}

/// What reading the chosen repositories gave back.
#[derive(Debug, Clone, PartialEq)]
pub struct Inspected {
    pub repos: Vec<Inventory>,
    /// The new draft, when the text or a repository changed since the last one.
    pub draft: Option<dawsha_missions::planning::Analysis>,
    pub fingerprint: String,
}

/// The text editors of the form. Each keeps its cursor and selection between frames.
#[derive(Default)]
pub struct Editors {
    pub source: text_editor::Content,
    pub constraints: text_editor::Content,
    pub title: text_editor::Content,
    pub paths: text_editor::Content,
    pub tests: text_editor::Content,
}

/// The New mission form: what was typed, the plan so far and why the last step could not be completed.
#[derive(Debug, Clone, PartialEq)]
pub struct WizardState {
    pub step: usize,
    pub editing: Option<Editing>,
    /// The chosen repositories, as recent folders, in the order they were chosen.
    pub selected: Vec<String>,
    pub plan: Plan,
    pub source: String,
    pub imported: String,
    pub imported_limits: String,
    /// The fingerprint of the text and repository heads the plan's tasks were drafted from.
    pub analyzed: String,
    pub filter: String,
    pub questions: Vec<String>,
    pub repos: Vec<Inventory>,
    pub task: usize,
    /// The "Depends on" field as typed; the plan holds the ids read from it.
    pub needs_text: String,
    pub mode: ImportMode,
    pub issue_project: String,
    /// The issue number as typed.
    pub issue_number: String,
    pub prior_shown: bool,
    pub summary: Option<Summary>,
    pub saving: bool,
    pub analyzing: bool,
    /// A document or work item is being read.
    pub importing: bool,
    pub error: Option<String>,
}

fn empty_plan() -> Plan {
    Plan {
        bases: None,
        title: String::new(),
        constraints: DEFAULT_CONSTRAINTS.into(),
        tasks: Vec::new(),
        workers: Vec::new(),
        reserve: 20,
        retries: 1,
        parallel: 1,
        autonomy: Autonomy::Step,
        allow_switch: Some(false),
    }
}

impl WizardState {
    /// A blank form for a new mission.
    pub fn new(recent: &[String]) -> Self {
        WizardState {
            step: 0,
            editing: None,
            selected: Vec::new(),
            plan: empty_plan(),
            source: String::new(),
            imported: String::new(),
            imported_limits: String::new(),
            analyzed: String::new(),
            filter: String::new(),
            questions: Vec::new(),
            repos: Vec::new(),
            task: 0,
            needs_text: String::new(),
            mode: ImportMode::Document,
            issue_project: recent.first().cloned().unwrap_or_default(),
            issue_number: "1".into(),
            prior_shown: false,
            summary: None,
            saving: false,
            analyzing: false,
            importing: false,
            error: None,
        }
    }

    /// The form that replans `mission`: it starts at Repositories with that mission's plan.
    pub fn edit(mission: &MissionView, recent: &[String]) -> Self {
        let selected = recent
            .iter()
            .filter(|folder| {
                mission
                    .plan
                    .tasks
                    .iter()
                    .any(|task| normalized(&task.repo) == normalized(folder))
            })
            .cloned()
            .collect();
        WizardState {
            step: 1,
            editing: Some(Editing {
                id: mission.id.clone(),
                revision: mission.revision,
            }),
            selected,
            plan: mission.plan.clone(),
            ..Self::new(recent)
        }
    }

    /// The first step the form can go back to.
    pub fn first_step(&self) -> usize {
        usize::from(self.editing.is_some())
    }

    /// Whether something runs off the window's thread for this form.
    pub fn pending(&self) -> bool {
        self.saving || self.analyzing || self.importing
    }

    /// Whether leaving the form would lose something the person typed, imported or chose.
    pub fn has_work(&self) -> bool {
        match self.editing {
            Some(_) => self.step > 1,
            None => !self.source.trim().is_empty() || !self.plan.tasks.is_empty(),
        }
    }

    /// The task shown on the Milestones step.
    pub fn current_task(&self) -> Option<&MissionTask> {
        self.plan.tasks.get(self.task)
    }

    /// The task shown on the Milestones step, to change it.
    pub fn current_task_mut(&mut self) -> Option<&mut MissionTask> {
        self.plan.tasks.get_mut(self.task)
    }

    /// Takes new text for the Source step and says what it will turn into.
    pub fn set_source(&mut self, text: String) {
        self.summary = summarize(&text, &self.imported);
        self.source = text;
    }
}

/// A path for comparison: forward slashes and no trailing one, in one case as Windows compares them.
fn normalized(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The first line of a task's text, trimmed.
pub fn first_line(text: &str) -> &str {
    text.trim().split('\n').next().unwrap_or_default().trim()
}

/// "1 task", "2 tasks".
pub fn plural(count: usize, word: &str) -> String {
    let end = if count == 1 { "" } else { "s" };
    format!("{count} {word}{end}")
}

fn summarize(source: &str, imported: &str) -> Option<Summary> {
    if source.trim().is_empty() {
        return None;
    }
    let none = [Inventory {
        root: String::new(),
        head: String::new(),
        files: Vec::new(),
    }];
    Some(match analyze(source, &none) {
        Ok(found) => {
            let checks = found.tasks.iter().map(|t| t.tests.len()).sum();
            let prefix = if imported.is_empty() {
                String::new()
            } else {
                format!("Imported {imported} · ")
            };
            Summary::Tasks {
                heading: format!(
                    "{prefix}{} · {}",
                    plural(found.tasks.len(), "task"),
                    plural(checks, "acceptance check")
                ),
                items: found
                    .tasks
                    .iter()
                    .take(5)
                    .map(|t| first_line(&t.title).to_string())
                    .collect(),
                more: found.tasks.len().saturating_sub(5),
            }
        }
        Err(error) => Summary::Problem(error),
    })
}
