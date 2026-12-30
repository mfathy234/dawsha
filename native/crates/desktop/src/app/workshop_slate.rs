//! What the board in the person's office says: the open items of the team board, the person's own open tasks, and the
//! agents. It reads what the app holds or saved on this PC and nothing else: no request goes out for it, and no task
//! changes.

use super::App;
use crate::frame::model::State;
use crate::home_todos::HomeTodo;
use crate::recent::same;
use crate::team_board_ui::work_stage;
use crate::workshop::slate::{Page, Row, Slate};
use crate::workshop::Room;
use dawsha_devops::model::WorkItem;

/// The colours of the marks: work in hand, work that waits, work that only has to be closed, and a general task.
const IN_HAND: u32 = 0x5b_8def;
const WAITS: u32 = 0xe0_a030;
const RESOLVED: u32 = 0x34_d399;
const GENERAL: u32 = 0x9f_b4ab;
/// States a provider may still send for work that is finished.
const FINISHED: [&str; 5] = ["closed", "done", "resolved", "removed", "completed"];

fn item(item: &WorkItem) -> Row {
    let who = item.assigned_to.as_deref().unwrap_or("").trim();
    Row {
        mark: match work_stage(&item.state) {
            "In progress" => IN_HAND,
            "To do" => WAITS,
            _ => RESOLVED,
        },
        title: item.title.clone(),
        side: if who.is_empty() {
            item.state.clone()
        } else {
            who.to_string()
        },
        ..Row::default()
    }
}

/// The open items of the team board for the project at `folder`, as far as the Board page has read them.
fn board(app: &App, folder: Option<&str>) -> Vec<Row> {
    let (Some(data), Some(folder)) = (&app.team_board.data, folder) else {
        return Vec::new();
    };
    let hidden = &app.settings.devops_hidden_project_ids;
    let projects = data.projects.iter();
    let projects = projects.filter(|one| !hidden.contains(&one.id) && same(&one.folder, folder));
    let open = |item: &&WorkItem| !FINISHED.contains(&item.state.trim().to_lowercase().as_str());
    projects
        .flat_map(|project| &project.items)
        .filter(open)
        .map(item)
        .collect()
}

/// Whether a task of Notes is the person's own, still open, and of this project or of none.
fn mine(task: &HomeTodo, folder: Option<&str>) -> bool {
    let here = match (&task.project, folder) {
        (None, _) => true,
        (Some(project), Some(folder)) => same(project, folder),
        (Some(_), None) => false,
    };
    !task.note && !task.done && task.author.is_none() && here
}

fn tasks(app: &App, folder: Option<&str>) -> Vec<Row> {
    let own = app.settings.home_todos.iter();
    let own = own.filter(|task| mine(task, folder));
    own.map(|task| Row {
        mark: if task.project.is_some() {
            WAITS
        } else {
            GENERAL
        },
        title: task.text.clone(),
        side: if task.project.is_some() {
            String::new()
        } else {
            "General".into()
        },
        ..Row::default()
    })
    .collect()
}

fn agents(rooms: &[Room]) -> Vec<Row> {
    let all = rooms
        .iter()
        .flat_map(|room| room.desks.iter().map(move |worker| (room.color, worker)));
    all.map(|(color, worker)| {
        let done = worker.done.min(worker.total);
        let state = match worker.state {
            State::Working => "Working",
            _ => "Resting",
        };
        Row {
            mark: color,
            title: worker.name.clone(),
            side: match worker.tag() {
                Some(tag) => tag.to_string(),
                None if worker.total > 0 => format!("{done} of {}", worker.total),
                None => state.to_string(),
            },
            share: (worker.total > 0).then_some(done as f32 / worker.total as f32),
            needs: worker.state == State::Needs,
        }
    })
    .collect()
}

/// The board with the agents of these rooms and nothing else, for a day that is played back.
pub fn of_agents(rooms: &[Room]) -> Slate {
    Slate::of(Page::Agents, agents(rooms))
}

/// The page the board shows now, with its rows.
pub fn slate(app: &App, rooms: &[Room]) -> Slate {
    let folder = super::notebook::facts_folder(app);
    let folder = folder.as_deref();
    let pages = [board(app, folder), tasks(app, folder), agents(rooms)];
    let page = Page::first(app.workshop.page, pages.each_ref().map(Vec::len));
    let [board, tasks, agents] = pages;
    Slate::of(
        page,
        match page {
            Page::Board => board,
            Page::Mine => tasks,
            Page::Agents => agents,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn my_tasks_are_the_open_ones_of_this_project_and_of_none() {
        let task = |project: Option<&str>| HomeTodo {
            text: "Write the notes".into(),
            project: project.map(str::to_string),
            ..HomeTodo::default()
        };
        let here = Some("C:/work/shop");
        assert!(mine(&task(None), here) && mine(&task(here), here));
        assert!(mine(&task(None), None));
        assert!(!mine(&task(Some("C:/work/other")), here));
        let done = HomeTodo {
            done: true,
            ..task(None)
        };
        let note = HomeTodo {
            note: true,
            ..task(None)
        };
        let agents = HomeTodo {
            author: Some("claude".into()),
            ..task(None)
        };
        assert!(!mine(&done, here) && !mine(&note, here) && !mine(&agents, here));
    }
}
