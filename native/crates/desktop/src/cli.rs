//! Routes local CLI commands to the native window's existing messages.

use crate::agent_control::folder::is_foreign_path;
use crate::app::layouts::LayoutMsg;
use crate::app::{self, App, Layout, Msg, ResumeEntry};
use crate::cli_sessions;
use crate::layouts;
use dawsha_cli::{CliCommand, Reply, Request};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

const NO_LAYOUTS: &str = "No saved layouts. Use Layouts in the top bar to save one.";
const NO_REPLACE: &str =
    "Dawsha does not stop open sessions from the command line. Use --alongside to add the layout.";

/// Applies a CLI request on the window thread and replies to the waiting command process.
pub fn handle(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    let parsed = dawsha_cli::parse(&request.args, &request.cwd);
    match parsed {
        Ok(CliCommand::Agent) => app::agent_request(app, request, reply),
        Ok(CliCommand::MissionsTool) => app::missions_request(app, request, reply),
        Ok(CliCommand::SessionTool) => app::session_tools::request(app, request, reply),
        Ok(CliCommand::Orchestrator) => app::orchestrator::request(app, request, reply),
        Ok(CliCommand::Http) => app::http::agents::request(app, request, reply),
        Ok(command) => dispatch(app, &request.cwd, command, reply),
        Err(error) => send_reply(reply, failure_with_exit(2, format!("dawsha: {error}"))),
    }
}

fn dispatch(app: &mut App, cwd: &str, command: CliCommand, reply: Sender<Reply>) -> Task<Msg> {
    match command {
        CliCommand::Open => send_reply(reply, success("Opened Dawsha")),
        CliCommand::OpenLayout { name, mode } => open_layout(app, &name, mode.as_deref(), reply),
        CliCommand::Start {
            target,
            path,
            agent,
            here,
        } => start_command(app, cwd, target, path, agent, here, reply),
        CliCommand::Missions => {
            let task = app::update(app, Msg::SetLayout(Layout::Missions));
            let _ = reply.send(success("Opened Missions"));
            task
        }
        CliCommand::Layouts => send_reply(reply, list_layouts(app)),
        CliCommand::UpdateAgents => app::agent_update_request(app, reply),
        CliCommand::Ls => send_reply(reply, list_projects(app)),
        CliCommand::Sessions { project } => sessions_command(app, project.as_deref(), reply),
        CliCommand::Resume {
            project,
            path,
            last,
            agent,
        } => resume_command(app, cwd, project, path, last, agent, reply),
        CliCommand::Add { path, name } => {
            let (result, task) = add_command(app, cwd, path, name);
            let _ = reply.send(result);
            task
        }
        command => send_reply(reply, Reply::preview(&format!("{command:?}"))),
    }
}

/// A saved layout of that name, or else the screen of that name.
fn open_layout(app: &mut App, query: &str, mode: Option<&str>, reply: Sender<Reply>) -> Task<Msg> {
    let Some(saved) = layouts::find(&app.settings.layouts, query) else {
        let Some(screen) = Layout::from_name(query) else {
            let why = format!("No layout named '{query}'. Run dawsha layouts.");
            return send_reply(reply, failure(why));
        };
        let task = app::update(app, Msg::SetLayout(screen));
        let _ = reply.send(success(format!("Opened {query}")));
        return task;
    };
    let name = layouts::name(saved).to_string();
    let id = layouts::id(saved).to_string();
    let count = layouts::pane_count_text(layouts::pane_count(saved));
    let running = app.panes.iter().any(|pane| !pane.ended());
    if running && mode == Some("replace") {
        return send_reply(reply, failure(NO_REPLACE));
    }
    let first = app::update(app, Msg::Layouts(LayoutMsg::Open(id)));
    if running && mode.is_none() {
        let asked = format!("Dawsha is asking whether to open layout '{name}'.");
        let _ = reply.send(success(asked));
        return first;
    }
    let second = if running {
        app::update(app, Msg::Layouts(LayoutMsg::Confirm))
    } else {
        Task::none()
    };
    let _ = reply.send(success(format!("Opening layout '{name}' ({count})")));
    Task::batch([first, second])
}

fn list_layouts(app: &App) -> Reply {
    if app.settings.layouts.is_empty() {
        return success(NO_LAYOUTS);
    }
    let rows: Vec<[String; 3]> = app
        .settings
        .layouts
        .iter()
        .map(|layout| {
            let mut projects: Vec<&str> = Vec::new();
            for entry in layouts::entries(layout) {
                let project = app
                    .settings
                    .sidebar
                    .projects
                    .iter()
                    .find(|project| project.id == entry.project)
                    .map_or("removed project", |project| project.name.as_str());
                if !projects.contains(&project) {
                    projects.push(project);
                }
            }
            [
                layouts::name(layout).to_string(),
                layouts::pane_count_text(layouts::pane_count(layout)),
                projects.join(", "),
            ]
        })
        .collect();
    success(table(["NAME", "PANES", "PROJECTS"], &rows))
}

fn table(headers: [&str; 3], rows: &[[String; 3]]) -> String {
    let widths = [0, 1].map(|column| {
        rows.iter()
            .map(|row| row[column].chars().count())
            .chain([headers[column].len()])
            .max()
            .unwrap_or(0)
            + 2
    });
    let line = |cells: [&str; 3]| {
        format!(
            "{:<first$}{:<second$}{}",
            cells[0],
            cells[1],
            cells[2],
            first = widths[0],
            second = widths[1]
        )
        .trim_end()
        .to_string()
    };
    std::iter::once(line(headers))
        .chain(rows.iter().map(|row| line([&row[0], &row[1], &row[2]])))
        .collect::<Vec<_>>()
        .join("\n")
}

fn start_command(
    app: &mut App,
    cwd: &str,
    target: Option<String>,
    path: Option<String>,
    agent: Option<String>,
    here: bool,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let folder = match &path {
        Some(path) => request_folder(app, path, cwd)
            .ok_or_else(|| "The folder is unavailable or is outside the allowed location.".into()),
        None => project_folder(app, target.as_deref()),
    };
    let folder = match folder {
        Ok(folder) => folder,
        Err(why) => return send_reply(reply, failure(why)),
    };
    let index = match agent.as_deref() {
        Some(agent) => agent_index(Some(agent)),
        None => default_agent_of(app, &folder).1,
    };
    let (first, second) = if here && app::start_here(app, index, &folder) {
        (Task::none(), Task::none())
    } else {
        (
            app::update(app, Msg::UseFolder(folder)),
            // Nobody may be at the window to answer, so it never asks for an account.
            app::start_on(app, index, Default::default()),
        )
    };
    let name = match target {
        Some(value) => value,
        None => path_name(path.as_deref().unwrap_or_default()),
    };
    let _ = reply.send(success(format!("Started a session in {name}")));
    Task::batch([first, second])
}

/// The folder of the project with this name.
fn project_folder(app: &App, name: Option<&str>) -> Result<String, String> {
    let name = name.unwrap_or_default();
    folders_for(app, Some(name))
        .and_then(|folders| folders.into_iter().next())
        .ok_or_else(|| format!("No project called {name}. Run dawsha ls."))
}

fn agent_index(agent: Option<&str>) -> usize {
    match agent {
        None | Some("claude") => 1,
        Some("codex") => 2,
        Some("agy") => 3,
        Some("shell") => 0,
        Some(_) => 1,
    }
}

/// The saved id and launcher of the folder's default agent; Claude when the project names none.
fn default_agent_of(app: &App, folder: &str) -> (&'static str, usize) {
    crate::app::sidebar::projects(app)
        .iter()
        .find(|project| crate::recent::same(&project.folder, folder))
        .map_or(("claude", 1), |project| {
            let (id, _, launcher) = crate::app::pages::default_agent(project);
            (id, launcher)
        })
}

fn send_reply(reply: Sender<Reply>, value: Reply) -> Task<Msg> {
    let _ = reply.send(value);
    Task::none()
}

fn sessions_command(app: &App, project: Option<&str>, reply: Sender<Reply>) -> Task<Msg> {
    let Some(folders) = folders_for(app, project) else {
        let name = project.map_or_else(String::new, |value| value.to_string());
        return send_reply(
            reply,
            failure(format!("No project named '{name}'. Run dawsha ls.")),
        );
    };
    read_sessions(folders, None, reply)
}

/// Reads the transcript folders off the window's thread; [`sessions_read`] answers the command.
fn read_sessions(
    folders: Vec<String>,
    resume: Option<Option<String>>,
    reply: Sender<Reply>,
) -> Task<Msg> {
    crate::work::perform(
        async move { cli_sessions::sessions_for(&folders) },
        move |found| Msg::CliSessions(reply.clone(), resume.clone(), found),
    )
}

/// Answers `sessions`, or resumes the newest session for `resume --last`, whose agent filter is in `resume`.
pub(crate) fn sessions_read(
    app: &mut App,
    reply: Sender<Reply>,
    resume: Option<Option<String>>,
    found: Vec<ResumeEntry>,
) -> Task<Msg> {
    match resume {
        Some(agent) => resume_newest(app, found, agent, reply),
        None => send_reply(reply, cli_sessions::reply_for(found)),
    }
}

fn resume_command(
    app: &mut App,
    cwd: &str,
    project: Option<String>,
    path: Option<String>,
    last: bool,
    agent: Option<String>,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let Some(folders) = resume_folders(app, cwd, project.as_deref(), path.as_deref()) else {
        return send_reply(
            reply,
            failure(format!(
                "No project named '{}'. Run dawsha ls.",
                project.map_or_else(String::new, |value| value.to_string())
            )),
        );
    };
    if last {
        return read_sessions(folders, Some(agent), reply);
    }
    let task = open_resume_picker(app, &folders, project.is_some());
    let _ = reply.send(success(if project.is_some() {
        folders.first().map_or_else(
            || "Opened the resume picker".into(),
            |folder| {
                format!(
                    "Opened the resume picker for {}",
                    crate::recent::label(folder)
                )
            },
        )
    } else {
        "Opened the resume picker".into()
    }));
    task
}

fn resume_folders(
    app: &App,
    cwd: &str,
    project: Option<&str>,
    path: Option<&str>,
) -> Option<Vec<String>> {
    if let Some(project) = project {
        folders_for(app, Some(project))
    } else if let Some(path) = path {
        Some(match folders_for_path(app, path, cwd) {
            Some(folder) => vec![folder],
            None => app.settings.recent_folders.clone(),
        })
    } else {
        Some(app.settings.recent_folders.clone())
    }
}

fn open_resume_picker(app: &mut App, folders: &[String], choose_project: bool) -> Task<Msg> {
    if choose_project {
        if let Some(folder) = folders.first() {
            let choose = app::update(app, Msg::UseFolder(folder.clone()));
            let open = app::update(app, Msg::ToggleResume);
            return Task::batch([choose, open]);
        }
    }
    app::update(app, Msg::ToggleResume)
}

fn resume_newest(
    app: &mut App,
    found: Vec<ResumeEntry>,
    agent: Option<String>,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let found = found.into_iter().find(|entry| {
        agent
            .as_deref()
            .is_none_or(|name| cli_sessions::agent_name(entry.session.agent) == name)
    });
    let Some(entry) = found else {
        return send_reply(reply, failure("No earlier sessions found."));
    };
    let title = entry.session.title.clone();
    let label = cli_sessions::session_label(entry.session.agent);
    let pane = crate::app::tabs::fronts(app).len().saturating_add(1);
    let task = app::update(app, Msg::Resume(entry));
    let _ = reply.send(success(format!(
        "Resumed '{title}' ({label}) in pane {pane}"
    )));
    task
}

fn add_command(app: &mut App, cwd: &str, path: String, name: Option<String>) -> (Reply, Task<Msg>) {
    let Some(folder) = request_folder(app, &path, cwd) else {
        return (
            failure(format!("{path}: the folder is unavailable.")),
            Task::none(),
        );
    };
    let named = name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let project = match named {
        Some(value) => value,
        None => crate::recent::label(&folder),
    };
    if app.settings.recent_folders.iter().any(|saved| {
        crate::recent::same(saved, &folder)
            || project_name(app, saved).eq_ignore_ascii_case(&project)
    }) {
        return (
            failure(format!(
                "A project named '{}' already exists. Use dawsha add <path> --name <name>.",
                project.to_lowercase()
            )),
            Task::none(),
        );
    }
    let task = app::update(
        app,
        Msg::RegisterProject {
            folder: folder.clone(),
            name,
        },
    );
    (success(format!("Added project {project} ({folder})")), task)
}

pub(crate) fn project_name(app: &App, folder: &str) -> String {
    let mut added = app.settings.sidebar.projects.iter();
    let renamed = added
        .find(|project| crate::recent::same(&project.folder, folder))
        .filter(|project| project.name != crate::frame::project::Project::new(folder).name);
    if let Some(project) = renamed {
        return project.name.clone();
    }
    match app
        .settings
        .project_names
        .iter()
        .find(|(saved, _)| crate::recent::same(saved, folder))
    {
        Some((_, name)) => name.clone(),
        None => crate::recent::label(folder),
    }
}

fn list_projects(app: &App) -> Reply {
    if app.settings.recent_folders.is_empty() {
        return success("No projects yet. Run dawsha add <path>.");
    }
    let rows: Vec<Vec<String>> = app
        .settings
        .recent_folders
        .iter()
        .map(|folder| {
            let open = app
                .panes
                .iter()
                .filter(|pane| {
                    pane.launch
                        .as_ref()
                        .is_some_and(|launch| crate::recent::same(&launch.cwd, folder))
                })
                .count();
            vec![
                project_name(app, folder),
                default_agent_of(app, folder).0.into(),
                folder.clone(),
                open.to_string(),
            ]
        })
        .collect();
    success(cli_sessions::table(
        &["NAME", "AGENT", "FOLDER", "SESSIONS"],
        &rows,
    ))
}

fn folders_for(app: &App, name: Option<&str>) -> Option<Vec<String>> {
    match name {
        None => Some(app.settings.recent_folders.clone()),
        Some(name) => app
            .settings
            .recent_folders
            .iter()
            .find(|folder| project_name(app, folder).eq_ignore_ascii_case(name))
            .cloned()
            .map(|folder| vec![folder]),
    }
}

fn folders_for_path(app: &App, path: &str, cwd: &str) -> Option<String> {
    let requested = resolve_folder(app, path, cwd)?;
    app.settings
        .recent_folders
        .iter()
        .find(|folder| {
            Path::new(folder)
                .canonicalize()
                .ok()
                .is_some_and(|saved| saved == requested)
        })
        .cloned()
}

/// The resolved folder a request names. A network or device path no project holds is refused before any file call.
fn resolve_folder(app: &App, path: &str, cwd: &str) -> Option<PathBuf> {
    let trusted: Vec<&str> = app
        .settings
        .recent_folders
        .iter()
        .map(String::as_str)
        .collect();
    let candidate = Path::new(path);
    let candidate = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        Path::new(cwd).join(candidate)
    };
    if [path, &candidate.to_string_lossy()]
        .iter()
        .any(|path| is_foreign_path(path, &trusted))
    {
        return None;
    }
    let canonical = candidate.canonicalize().ok()?;
    canonical.is_dir().then_some(canonical)
}

fn request_folder(app: &App, path: &str, cwd: &str) -> Option<String> {
    resolve_folder(app, path, cwd).map(|folder| display_folder(&folder))
}

fn display_folder(folder: &Path) -> String {
    let value = folder.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        value.into_owned()
    }
}

pub(crate) fn success(out: impl Into<String>) -> Reply {
    Reply {
        ok: true,
        exit: 0,
        out: out.into(),
    }
}

pub(crate) fn failure(out: impl Into<String>) -> Reply {
    failure_with_exit(1, out)
}

fn failure_with_exit(exit: i32, out: impl Into<String>) -> Reply {
    Reply {
        ok: false,
        exit,
        out: out.into(),
    }
}

fn path_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map_or(path, |name| name)
        .to_string()
}
