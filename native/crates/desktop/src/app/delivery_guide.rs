use super::{App, Msg};
use crate::delivery_detail::DetailView;
use crate::delivery_guide::{self as guide, Saved};
use crate::delivery_ui::DeliveryMsg as Dm;
use crate::pane::Kind;
use iced::Task;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The agents that can write a guide.
pub const AGENTS: [Kind; 2] = [Kind::Claude, Kind::Codex];

/// The agent and model chosen for one guide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub kind: Kind,
    pub model: Option<String>,
}

/// The pull request identity a background answer belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub folder: String,
    pub number: u64,
    pub head_sha: String,
}

/// The guide state for the pull request open in the review pane.
#[derive(Clone, Debug, Default)]
pub struct GuideState {
    pub pick: Option<Pick>,
    pub writing: Option<Writing>,
    pub failed: Option<String>,
    pub saved: Option<Saved>,
    pub step: usize,
    pub shown: bool,
}

/// A guide request in flight.
#[derive(Clone, Debug)]
pub struct Writing {
    pub key: String,
    pub asked: Asked,
    pub cancel: Arc<AtomicBool>,
}

/// Messages for making and reading a pull request guide.
#[derive(Clone, Debug)]
pub enum GuideMsg {
    OpenPick,
    ClosePick,
    Agent(Kind),
    Model(Option<String>),
    Write,
    Cancel,
    Answered {
        key: String,
        asked: Asked,
        detail: Box<DetailView>,
        by: String,
        result: Result<String, String>,
    },
    Show(bool),
    Step(usize),
    Back,
    Next,
}

impl GuideState {
    /// Whether the saved guide belongs to a different pull request commit.
    pub fn stale(&self, head_sha: &str) -> bool {
        self.saved
            .as_ref()
            .is_some_and(|saved| saved.head_sha != head_sha)
    }

    /// Forgets the guide of the pull request being left, and stops an agent that still writes one.
    pub(super) fn leave(&mut self) {
        if let Some(writing) = &self.writing {
            writing.cancel.store(true, Ordering::Relaxed);
        }
        *self = Self::default();
    }
}

fn wrap(message: GuideMsg) -> Msg {
    Msg::Delivery(Dm::Guide(message))
}

fn key(asked: &Asked) -> String {
    format!("{}#{}", asked.folder, asked.number)
}

fn current(app: &App) -> Option<(Asked, DetailView)> {
    let pane = app.delivery.detail.as_ref()?;
    let detail = pane.view.as_ref()?.clone();
    Some((
        Asked {
            folder: pane.folder.clone(),
            number: pane.number,
            head_sha: detail.head_sha.clone(),
        },
        detail,
    ))
}

fn same_open(app: &App, asked: &Asked) -> bool {
    matches_open(current(app).map(|(now, _)| now), asked)
}

fn matches_open(open: Option<Asked>, asked: &Asked) -> bool {
    open.as_ref() == Some(asked)
}

pub(super) fn update(app: &mut App, message: GuideMsg) -> Task<Msg> {
    match message {
        GuideMsg::OpenPick => {
            open_pick(app);
            return super::chat_box::read_models(app);
        }
        GuideMsg::ClosePick => app.delivery.guide.pick = None,
        GuideMsg::Agent(kind) => {
            if let Some(pick) = app.delivery.guide.pick.as_mut() {
                pick.kind = kind;
                pick.model = None;
            }
        }
        GuideMsg::Model(model) => {
            if let Some(pick) = app.delivery.guide.pick.as_mut() {
                pick.model = model;
            }
        }
        GuideMsg::Write => return write(app),
        GuideMsg::Cancel => {
            if let Some(writing) = app.delivery.guide.writing.take() {
                writing.cancel.store(true, Ordering::Relaxed);
            }
        }
        GuideMsg::Answered {
            key,
            asked,
            detail,
            by,
            result,
        } => answered(app, &key, &asked, &detail, &by, result),
        GuideMsg::Show(shown) => {
            app.delivery.guide.shown = shown;
            if shown {
                return reveal_step(app.delivery.guide.step);
            }
        }
        GuideMsg::Step(step) => return select_step(app, step),
        GuideMsg::Back => return move_step(app, false),
        GuideMsg::Next => return move_step(app, true),
    }
    Task::none()
}

fn open_pick(app: &mut App) {
    let kind = AGENTS
        .into_iter()
        .find(|kind| super::start_chat::installed(app, *kind))
        .unwrap_or(Kind::Claude);
    app.delivery.guide.pick = Some(Pick { kind, model: None });
}

/// Shows the guide kept for the pull request that has just been read, when there is one.
pub(super) fn opened(app: &mut App) {
    let Some((asked, _)) = current(app) else {
        return;
    };
    if app.delivery.guide.saved.is_some() {
        return;
    }
    match guide::load_saved(&dawsha_supervisor::paths::data_dir()) {
        Ok(guides) => {
            app.delivery.guide.saved = guides
                .into_iter()
                .filter(|saved| saved.key == key(&asked))
                .max_by_key(|saved| (saved.head_sha == asked.head_sha, saved.at));
        }
        Err(error) => eprintln!("{error}"),
    }
}

fn write(app: &mut App) -> Task<Msg> {
    let Some(pick) = app.delivery.guide.pick.clone() else {
        return Task::none();
    };
    let Some((asked, detail)) = current(app) else {
        app.delivery.guide.failed = Some("Wait for the pull request to load.".into());
        return Task::none();
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let asked_key = key(&asked);
    app.delivery.guide.writing = Some(Writing {
        key: asked_key.clone(),
        asked: asked.clone(),
        cancel: cancel.clone(),
    });
    app.delivery.guide.pick = None;
    app.delivery.guide.failed = None;
    let (prompt, _omitted) = guide::prompt(&detail);
    let by = byline(app, &pick);
    let data = dawsha_supervisor::paths::data_dir();
    let project_folder = app
        .delivery
        .detail
        .as_ref()
        .map(|pane| pane.folder.clone())
        .filter(|folder| !folder.trim().is_empty());
    crate::work::perform(
        async move { ask_agent(pick, project_folder, data, prompt, cancel).await },
        move |result| {
            wrap(GuideMsg::Answered {
                key: asked_key,
                asked,
                detail: Box::new(detail),
                by,
                result,
            })
        },
    )
}

/// Who writes it, in words: "Claude" or "Claude Haiku 5.5".
fn byline(app: &App, pick: &Pick) -> String {
    let models = app.models.now().models;
    let model = pick
        .model
        .as_ref()
        .and_then(|id| models.iter().find(|model| model.id == *id));
    model.map_or_else(
        || pick.kind.label().to_string(),
        crate::model_list::full_name,
    )
}

async fn ask_agent(
    pick: Pick,
    folder: Option<String>,
    data: PathBuf,
    prompt: String,
    cancel: Arc<AtomicBool>,
) -> Result<String, String> {
    let folder = match folder {
        Some(folder) => PathBuf::from(folder),
        None => empty_context_folder(&data)?,
    };
    if !dawsha_core::local_path::is_local(&folder)
        || !dawsha_core::local_path::stays_local(&folder)
        || !folder.is_dir()
    {
        return Err("The review folder is not a local folder that is still there.".into());
    }
    let codex_mcp = codex_check(pick.kind, &folder).await?;
    let args = question_args(&pick, codex_mcp.as_ref())?;
    let program =
        crate::agent_program::find(pick.kind, None, &args, &crate::agent_program::this_pc())?;
    let args = program.before.into_iter().chain(args).collect();
    let question = crate::agent_once::Question {
        kind: pick.kind,
        program: program.program,
        args,
        folder: folder.to_string_lossy().into_owned(),
        claude_home: None,
        prompt,
        limit: Duration::from_secs(5 * 60),
    };
    tokio::task::spawn_blocking(move || crate::agent_once::ask(&question, &cancel))
        .await
        .map_err(|_| "The review guide worker stopped unexpectedly.".to_string())?
        .map(|answer| answer.text)
}

fn empty_context_folder(data: &std::path::Path) -> Result<PathBuf, String> {
    if !dawsha_core::local_path::is_local(data) || !dawsha_core::local_path::stays_local(data) {
        return Err("The review folder is not a local folder that is still there.".into());
    }
    let folder = data.join("review-guide-context");
    if !dawsha_core::local_path::is_local(&folder) || !dawsha_core::local_path::stays_local(&folder)
    {
        return Err("The review folder is not a local folder that is still there.".into());
    }
    std::fs::create_dir_all(&folder)
        .map_err(|_| "The review folder could not be prepared.".to_string())?;
    Ok(folder)
}

async fn codex_check(
    kind: Kind,
    folder: &std::path::Path,
) -> Result<Option<crate::side_chat::CodexMcpOff>, String> {
    if kind != Kind::Codex {
        return Ok(None);
    }
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|home| home.join(".codex"))
        .ok_or_else(|| "The Codex home folder is not available.".to_string())?;
    let folder = folder.to_string_lossy().into_owned();
    crate::side_chat::check_codex_mcp_for(None, crate::agent_program::this_pc(), home, &folder)
        .await
        .map(Some)
}

fn question_args(
    pick: &Pick,
    codex_mcp: Option<&crate::side_chat::CodexMcpOff>,
) -> Result<Vec<String>, String> {
    match pick.kind {
        Kind::Claude => crate::agent_once::claude_args(None, pick.model.as_deref()),
        Kind::Codex => crate::agent_once::codex_args(
            None,
            None,
            pick.model.as_deref(),
            codex_mcp.ok_or_else(|| "Codex MCP servers must be checked first.".to_string())?,
        ),
        Kind::Antigravity | Kind::Shell => Err("Choose Claude or Codex for a review guide.".into()),
    }
}

fn answered(
    app: &mut App,
    asked_key: &str,
    asked: &Asked,
    detail: &DetailView,
    by: &str,
    result: Result<String, String>,
) {
    if app
        .delivery
        .guide
        .writing
        .as_ref()
        .is_some_and(|writing| writing.key == asked_key && writing.asked == *asked)
    {
        app.delivery.guide.writing = None;
    }
    let text = match result {
        Ok(text) => text,
        Err(error) => {
            if error == crate::agent_once::CANCELLED {
                return;
            }
            failed(app, asked, error);
            return;
        }
    };
    let saved = match saved_answer(asked_key, asked, detail, by, &text) {
        Ok(saved) => saved,
        Err(error) => {
            failed(app, asked, error);
            return;
        }
    };
    if let Err(error) = guide::save_saved(&dawsha_supervisor::paths::data_dir(), &saved) {
        if same_open(app, asked) {
            app.delivery.guide.failed = Some(error);
        }
        return;
    }
    if same_open(app, asked) {
        app.delivery.guide.saved = Some(saved);
        app.delivery.guide.step = 0;
        app.delivery.guide.shown = true;
        app.delivery.guide.failed = None;
    }
}

fn saved_answer(
    key: &str,
    asked: &Asked,
    detail: &DetailView,
    by: &str,
    text: &str,
) -> Result<Saved, String> {
    let steps = guide::checked_json(text, detail)
        .map_err(|_| "The agent's answer could not be used.".to_string())?
        .steps;
    Ok(Saved {
        key: key.to_string(),
        head_sha: asked.head_sha.clone(),
        by: by.to_string(),
        steps,
        reviewed: Vec::new(),
        at: crate::services::now_millis(),
    })
}

fn failed(app: &mut App, asked: &Asked, error: String) {
    if same_open(app, asked) {
        app.delivery.guide.failed = Some(error);
    }
}

fn select_step(app: &mut App, step: usize) -> Task<Msg> {
    if app
        .delivery
        .guide
        .saved
        .as_ref()
        .is_some_and(|saved| step < saved.steps.len())
    {
        app.delivery.guide.step = step;
        return reveal_step(step);
    }
    Task::none()
}

fn move_step(app: &mut App, next: bool) -> Task<Msg> {
    let Some(saved) = app.delivery.guide.saved.as_mut() else {
        return Task::none();
    };
    let last = saved.steps.len().saturating_sub(1);
    let step = app.delivery.guide.step.min(last);
    let target_step = if next {
        if !saved.reviewed.contains(&step) {
            saved.reviewed.push(step);
        }
        (step + 1).min(last)
    } else {
        step.saturating_sub(1)
    };
    app.delivery.guide.step = target_step;
    if let Err(error) = guide::save_saved(&dawsha_supervisor::paths::data_dir(), saved) {
        app.delivery.guide.failed = Some(error);
    }
    reveal_step(target_step)
}

fn reveal_step(step: usize) -> Task<Msg> {
    let target = iced::widget::Id::from(format!("review-guide-step-{step}"));
    let scroll = iced::widget::Id::new(crate::delivery_review::SCROLL_ID);
    let reveal = crate::ui::reveal::Reveal::new(scroll.clone(), target);
    iced::advanced::widget::operate(reveal).then(move |y| {
        iced::widget::operation::scroll_to(
            scroll.clone(),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(head_sha: &str) -> Saved {
        Saved {
            key: "repo#7".into(),
            head_sha: head_sha.into(),
            by: "Claude Code".into(),
            steps: Vec::new(),
            reviewed: Vec::new(),
            at: 1,
        }
    }

    #[test]
    fn saved_guide_is_stale_after_the_commit_moves() {
        let state = GuideState {
            saved: Some(saved("old-head")),
            ..GuideState::default()
        };
        assert!(state.stale("new-head"));
        assert!(!state.stale("old-head"));
    }

    #[test]
    fn late_answer_is_visible_only_for_the_pull_request_that_asked() {
        let asked = Asked {
            folder: "repo".into(),
            number: 7,
            head_sha: "head".into(),
        };
        let other = Asked {
            folder: "repo".into(),
            number: 8,
            head_sha: "head".into(),
        };
        assert!(matches_open(Some(asked.clone()), &asked));
        assert!(!matches_open(Some(other), &asked));
    }
}
