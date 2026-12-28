//! The To-do, Pull requests and Pick up cards of Home.

use crate::app::{App, HomeCardMsg, Msg, ResumeEntry};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Look, Role, Tone};
use iced::widget::{column, mouse_area, responsive, row, Column};
use iced::{Element, Length};

use super::home_marks::agent_mark;

const PRS_MAX: usize = 6;
const PAST_MAX: usize = 6;
/// Under this width a past session's age goes on its second line.
const NARROW_PAST: f32 = 300.0;
const LANES: [&str; 3] = ["Needs you", "Ready to merge", "Waiting on others"];

fn send(message: HomeCardMsg) -> Msg {
    Msg::HomeCard(message)
}

pub(super) fn todo_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    if !app.settings.home_todos.iter().any(|todo| todo.done) {
        return Vec::new();
    }
    vec![ui::btn(&look, Kind::Ghost, "Clear done")
        .size(ui::Size::Sm)
        .on_press(send(HomeCardMsg::TodoClearDone))
        .into()]
}

fn project_name(app: &App, folder: &str) -> String {
    crate::cli::project_name(app, folder)
}

pub(super) fn todo_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let chosen = app
        .home
        .cards
        .todo_project
        .as_deref()
        .map_or_else(|| "No project".to_string(), |f| project_name(app, f));
    let form = row![
        ui::field(
            &look,
            "Add a to-do and press Enter",
            app.home.cards.todo_draft.clone()
        )
        .on_input(|text| send(HomeCardMsg::TodoDraft(text)))
        .on_submit(send(HomeCardMsg::TodoAdd)),
        ui::btn(&look, Kind::Ghost, ui::fit_text(&chosen, 16))
            .icon(icons::FOLDER)
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::TodoMenu)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut body = column![form].spacing(ui::tokens::SP2);
    if app.home.cards.todo_menu {
        let options = std::iter::once((None, "No project".to_string())).chain(
            app.settings.project_folders().into_iter().map(|folder| {
                let name = project_name(app, &folder);
                (Some(folder), name)
            }),
        );
        body = body.push(options.fold(Column::new(), |menu, (folder, name)| {
            menu.push(
                ui::list_row(&look, name)
                    .light()
                    .compact()
                    .selected(folder == app.home.cards.todo_project)
                    .on_press(send(HomeCardMsg::TodoProject(folder))),
            )
        }));
    }
    // Notes live on their own page; this card is the tasks of the one list.
    let todos: Vec<_> = app
        .settings
        .home_todos
        .iter()
        .filter(|todo| !todo.note)
        .collect();
    if todos.is_empty() {
        body = body.push(ui::empty_line(&look, "Nothing on your list."));
    }
    for todo in &todos {
        let id = todo.id.clone();
        let mut line = row![
            ui::check(&look, "", todo.done, move |_| send(
                HomeCardMsg::TodoToggle(id.clone())
            )),
            ui::fill_line(
                &look,
                Role::Body,
                if todo.done { Ink::Text3 } else { Ink::Text },
                todo.text.clone()
            ),
        ]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
        if let Some(folder) = &todo.project {
            line = line.push(ui::line(
                &look,
                Role::Caption,
                Ink::Text3,
                project_name(app, folder),
            ));
        }
        line = line.push(ui::icon_btn(
            &look,
            icons::CLOSE,
            "Remove",
            ui::IconSize::Sm,
            false,
            Some(send(HomeCardMsg::TodoRemove(todo.id.clone()))),
        ));
        body = body.push(line);
    }
    if !todos.is_empty() {
        let open = todos.iter().filter(|todo| !todo.done).count();
        body = body.push(ui::tc(
            &look,
            Role::Caption,
            Ink::Text3,
            format!("{open} open · {} done", todos.len() - open),
        ));
    }
    plans(app, &look, body).into()
}

fn plans(app: &App, look: &Look, mut body: Column<'static, Msg>) -> Column<'static, Msg> {
    let running = app
        .panes
        .iter()
        .enumerate()
        .filter_map(|(index, pane)| {
            let todo = app.todo_feed.get(&pane.snapshot.session)?;
            (todo.done < todo.total).then_some((index, pane, todo))
        })
        .collect::<Vec<_>>();
    if running.is_empty() {
        return body;
    }
    body = body.push(ui::tc(
        look,
        Role::Caption,
        Ink::Text3,
        "Your agents are working on",
    ));
    for (index, pane, todo) in running {
        let current = if todo.current.is_empty() {
            "Planning".to_string()
        } else {
            todo.current.clone()
        };
        let session = pane.snapshot.session;
        let state = crate::app::todo_feed::state_of_session(app, session);
        let held = crate::todo_truth::active(app.todo_plans.get(&session).map(Vec::as_slice));
        let current = if held > 0 && !crate::todo_truth::turns(state) {
            format!(
                "{} · {current}",
                crate::todo_truth::active_words(held, state)
            )
        } else {
            current
        };
        let line = row![
            agent_mark(look, pane.kind, app.settings.theme),
            column![
                ui::fill_line(look, Role::Body, Ink::Text, pane.name.clone()),
                ui::fill_line(look, Role::Caption, Ink::Text3, current),
            ]
            .width(iced::Length::Fill),
            ui::line(
                look,
                Role::Caption,
                Ink::Text3,
                format!("{}/{}", todo.done, todo.total)
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
        let area = mouse_area(line)
            .on_press(Msg::HomeOpen(index))
            .interaction(iced::mouse::Interaction::Pointer);
        body = body.push(ui::focus::stop(area).press(move || vec![Msg::HomeOpen(index)]));
    }
    body
}

pub(super) fn prs_tools(p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    vec![ui::btn(&look, Kind::Ghost, "Board")
        .size(ui::Size::Sm)
        .on_press(Msg::SetLayout(crate::app::Layout::TeamBoard))
        .into()]
}

pub(super) fn prs_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let Some(load) = &app.home.pr else {
        return ui::card_loading(&look, ui::Shape::Lines);
    };
    let mut rows = load
        .listed
        .iter()
        .filter_map(|listed| {
            let lane = crate::team_board_rows::pr_lane(&listed.pr)?;
            let at = LANES.iter().position(|name| *name == lane);
            Some((at.unwrap_or(LANES.len() - 1), listed))
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|(lane, _)| *lane);
    if rows.is_empty() {
        return match &load.error {
            Some(error) => ui::card_failed(&look, error.clone(), send(HomeCardMsg::RetryPrs)),
            None => ui::empty_line(&look, "No open pull requests."),
        };
    }
    let mut counts = row![].spacing(ui::tokens::SP2);
    for (at, name) in LANES.iter().enumerate() {
        let count = rows.iter().filter(|(lane, _)| *lane == at).count();
        let tone = match at {
            0 => Tone::Needs,
            1 => Tone::Done,
            _ => Tone::Muted,
        };
        counts =
            counts.push(ui::chip(&look, tone, format!("{count} {name}")).size(ui::ChipSize::Sm));
    }
    let mut body = column![counts.wrap()].spacing(ui::tokens::SP2);
    for (_, listed) in rows.into_iter().take(PRS_MAX) {
        let mut entry = ui::list_row(&look, listed.pr.title.clone())
            .light()
            .secondary(crate::home_pr::subtitle(listed));
        if listed.pr.new_comments > 0 {
            entry = entry.meta(format!("{} new", listed.pr.new_comments));
        }
        if !listed.pr.url.is_empty() {
            entry = entry.on_press(Msg::OpenExternal(listed.pr.url.clone()));
        }
        body = body.push(entry);
    }
    body.into()
}

pub(super) fn resume_tools(p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    vec![ui::btn(&look, Kind::Ghost, "More")
        .size(ui::Size::Sm)
        .on_press(Msg::ToggleResume)
        .into()]
}

pub(super) fn resume_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let Some(past) = &app.home.cards.resume else {
        return ui::card_loading(&look, ui::Shape::Lines);
    };
    if past.is_empty() {
        return ui::empty_line(&look, "No past conversations yet.");
    }
    let now = std::time::SystemTime::now();
    let mut closed = super::home_quiet::closed(app).peekable();
    if closed.peek().is_none() {
        return ui::empty_line(&look, "Every recent conversation is open.");
    }
    closed
        .take(PAST_MAX)
        .fold(Column::new().spacing(2), |list, entry| {
            list.push(past_row(app, &look, entry, now))
        })
        .into()
}

pub(super) fn past_row(
    app: &App,
    look: &Look,
    entry: &ResumeEntry,
    now: std::time::SystemTime,
) -> Element<'static, Msg> {
    use dawsha_agents::scan::Agent;
    let kind = match entry.session.agent {
        Agent::Claude => crate::pane::Kind::Claude,
        Agent::Codex => crate::pane::Kind::Codex,
        Agent::Agy => crate::pane::Kind::Antigravity,
    };
    let minutes = now
        .duration_since(entry.session.modified)
        .map_or(0, |d| d.as_secs() / 60);
    let ago = match minutes {
        m if m < 1 => "just now".to_string(),
        m if m < 60 => format!("{m}m ago"),
        m if m < 24 * 60 => format!("{}h ago", m / 60),
        m => format!("{}d ago", m / (24 * 60)),
    };
    let (look, theme) = (*look, app.settings.theme);
    let title = entry.session.title.clone();
    let project = project_name(app, &entry.folder);
    let resume = Msg::Resume(entry.clone());
    responsive(move |size| {
        let row = ui::list_row(&look, title.clone())
            .light()
            .lead(ui::Lead::Element(agent_mark(&look, kind, theme)))
            .on_press(resume.clone());
        // A narrow card gives the title the age's column.
        if size.width < NARROW_PAST {
            row.secondary(format!("{project} · {ago}")).into()
        } else {
            row.secondary(project.clone()).meta(ago.clone()).into()
        }
    })
    .height(Length::Fixed(ui::tokens::ROW_TALL))
    .into()
}
