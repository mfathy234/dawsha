//! The Resume list: saved sessions on the left, what the selected one was about on the right.

use super::home_marks::agent_mark;
use super::menus::ago;
use super::resume_preview::preview;
use crate::app::resume_picker::{open_pane, title_of, visible, PickerMsg};
use crate::app::{missing_project_notice, App, Msg, ResumeEntry};
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Lead, Look, Role};
use dawsha_agents::scan::Agent;
use dawsha_core::ids::SessionId;
use iced::alignment::Alignment;
use iced::widget::{column, container, responsive, row, Column, Space};
use iced::{Element, Length};

const WIDTH: f32 = 680.0;
const HEIGHT: f32 = 560.0;
const TOP: f32 = 54.0;
const LIST_WIDTH: f32 = 360.0;
const DAY: i64 = 86_400_000;

pub(super) fn picker<'a>(app: &'a App, p: Palette) -> Element<'a, Msg> {
    responsive(move |size| {
        let look = Look::new(p);
        let width = WIDTH.min(size.width - ui::tokens::SP7);
        let height = HEIGHT.min(size.height - TOP - ui::tokens::SP6);
        let shown = visible(app);
        let selected = app.resume_ui.selected.min(shown.len().saturating_sub(1));
        let entry = shown.get(selected).copied();
        // With nothing to list, what is said about it takes the whole card.
        let body: Element<'a, Msg> = if shown.is_empty() {
            list(app, &look, &shown, selected)
        } else {
            row![
                container(list(app, &look, &shown, selected))
                    .width(Length::Fixed(LIST_WIDTH.min(width * 0.55))),
                ui::seam_v(&look),
                container(preview(app, &look, entry)).width(Length::Fill),
            ]
            .into()
        };
        let card = column![
            head(app, &look),
            ui::seam(&look),
            container(body).width(Length::Fill).height(Length::Fill),
            ui::seam(&look),
            foot(&look, &shown),
        ];
        let popup = ui::menu(
            &look,
            width,
            vec![container(card).height(Length::Fixed(height)).into()],
        );
        let popup = ui::popup_centered(popup, TOP, Msg::ToggleResume);
        match &app.resume_ui.confirm {
            Some((old, entry)) => {
                iced::widget::stack![popup, question(app, &look, *old, entry)].into()
            }
            None => popup,
        }
    })
    .into()
}

fn question<'a>(app: &App, look: &Look, old: SessionId, entry: &ResumeEntry) -> Element<'a, Msg> {
    let name = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == old)
        .map_or_else(|| "this pane".to_string(), |pane| pane.name.clone());
    let consequence = format!(
        "will be stopped, and ‘{}’ resumed in its place. Its files stay on disk.",
        ui::isolate(&title_of(app, entry))
    );
    let question = ui::confirm(
        look,
        ui::Verb::Replace,
        "session",
        &name,
        &consequence,
        Msg::Picker(PickerMsg::ConfirmReplace),
        Msg::Picker(PickerMsg::CancelReplace),
    );
    ui::dialog_layer(look, question)
}

fn folders(app: &App) -> Vec<String> {
    let mut folders = app.settings.recent_folders.clone();
    if let Some(current) = app.settings.folder.as_ref() {
        if !folders.iter().any(|f| crate::recent::same(f, current)) {
            folders.insert(0, current.clone());
        }
    }
    folders
}

fn head<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let folders = folders(app);
    let all = app.resume_project.is_none();
    let chosen = app
        .resume_project
        .clone()
        .or_else(|| folders.first().cloned());
    let every = folders.first().cloned();
    let search = ui::field(look, "Search sessions", app.resume_query.clone())
        .search()
        .id(crate::app::resume_picker::search_id())
        .on_input(Msg::ResumeQuery);
    let mut filters = row![container(search).width(Length::Fill)]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if let Some(name) = chosen.as_deref().map(crate::recent::label) {
        filters = filters.push(
            ui::btn(look, ui::Kind::Default, ui::fit_text(&name, 22))
                .trailing(icons::CHEVRON_DOWN)
                .on_press(Msg::ToggleResumeProjects),
        );
    }
    let mut kinds = vec![ui::tab(
        "All",
        app.resume_agent.is_none(),
        Msg::ResumeAgent(None),
    )];
    for (agent, label) in [
        (Agent::Claude, "Claude Code"),
        (Agent::Codex, "Codex"),
        (Agent::Agy, "Antigravity"),
    ] {
        kinds.push(
            ui::tab(
                label,
                app.resume_agent == Some(agent),
                Msg::ResumeAgent(Some(agent)),
            )
            .lead(agent_mark(look, kind_of(agent), app.settings.theme)),
        );
    }
    let agents = ui::tabs(look, false, kinds);
    let scopes = row![
        agents,
        Space::new().width(Length::Fill),
        ui::check(look, "All projects", all, move |on| {
            Msg::ResumeProject(if on { None } else { every.clone() })
        }),
        ui::check(look, "Automatic", app.resume_ui.automatic, |on| {
            Msg::Picker(PickerMsg::Automatic(on))
        }),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    let top = row![
        ui::segmented(
            look,
            ui::SegStyle::Quiet,
            false,
            vec![
                ui::segment("New", false, Msg::Picker(PickerMsg::New)).lead(icons::PLUS),
                ui::segment("Resume", true, Msg::Picker(PickerMsg::Select(0))).lead(icons::HISTORY),
            ],
        ),
        Space::new().width(Length::Fill),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Tab switches agent · Ctrl+R toggles New/Resume"
        ),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close",
            IconSize::Md,
            false,
            Some(Msg::ToggleResume)
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let mut body = column![top, filters, scopes].spacing(ui::tokens::SP3);
    if app.resume_project_menu {
        let rows = folders.iter().map(|folder| {
            let selected = app
                .resume_project
                .as_deref()
                .is_some_and(|c| crate::recent::same(c, folder));
            ui::menu_item(
                look,
                Lead::Icon(icons::FOLDER),
                crate::recent::label(folder),
                None,
                selected,
                Some(Msg::ResumeProject(Some(folder.clone()))),
            )
        });
        body = body.push(ui::scroll_fit(
            look,
            Column::with_children(rows),
            ui::tokens::ROW_TALL * 3.0,
        ));
    }
    if let Some(missing) =
        missing_project_notice(&app.resume_missing, app.resume_project.as_deref())
    {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, missing));
    }
    container(body).padding(ui::tokens::SP3).into()
}

fn millis(when: std::time::SystemTime) -> i64 {
    when.duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub(super) fn start_of_today() -> i64 {
    chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|at| at.and_local_timezone(chrono::Local).earliest())
        .map_or(0, |at| at.timestamp_millis())
}

pub(super) fn age_group(today: i64, at: i64) -> &'static str {
    if at >= today {
        "Today"
    } else if at >= today - DAY {
        "Yesterday"
    } else if at >= today - 6 * DAY {
        "This week"
    } else {
        "Older"
    }
}

pub(super) fn kind_of(agent: Agent) -> Kind {
    match agent {
        Agent::Claude => Kind::Claude,
        Agent::Codex => Kind::Codex,
        Agent::Agy => Kind::Antigravity,
    }
}

fn list<'a>(
    app: &'a App,
    look: &Look,
    shown: &[&'a ResumeEntry],
    selected: usize,
) -> Element<'a, Msg> {
    if app.resumable.is_none() {
        return container(ui::loading(look, "Loading sessions…"))
            .padding(ui::tokens::SP4)
            .into();
    }
    if shown.is_empty() {
        return empty(app, look);
    }
    let today = start_of_today();
    let mut rows = Column::new().spacing(ui::tokens::SP_H);
    let mut group = "";
    for (index, entry) in shown.iter().enumerate() {
        let age = age_group(today, millis(entry.session.modified));
        if age != group {
            group = age;
            rows = rows.push(ui::menu_group(look, group));
        }
        rows = rows.push(session_row(app, look, entry, index, index == selected));
    }
    container(ui::scroll(look, rows))
        .padding(ui::tokens::SP1)
        .height(Length::Fill)
        .into()
}

fn empty(app: &App, look: &Look) -> Element<'static, Msg> {
    let filtered = !app.resume_query.trim().is_empty() || app.resume_agent.is_some();
    let project = app.resume_project.as_deref().map(crate::recent::label);
    let text = match (filtered, project) {
        (true, _) => "No sessions match.".to_string(),
        (false, Some(name)) => format!(
            "No earlier sessions in {}. Start one with New.",
            ui::isolate(&name)
        ),
        (false, None) => "No earlier sessions found. Start one with New.".to_string(),
    };
    let mut body = column![ui::empty_line(look, text)].spacing(ui::tokens::SP3);
    if !filtered {
        body = body.push(
            ui::btn(look, ui::Kind::Default, "New session")
                .size(ui::Size::Sm)
                .on_press(Msg::Picker(PickerMsg::New)),
        );
    }
    container(body).padding(ui::tokens::SP4).into()
}

fn session_row<'a>(
    app: &'a App,
    look: &Look,
    entry: &ResumeEntry,
    index: usize,
    selected: bool,
) -> Element<'a, Msg> {
    let id = &entry.session.id;
    let mut meta = Vec::new();
    if app.resume_project.is_none() {
        meta.push(ui::isolate(&crate::recent::label(&entry.folder)));
    }
    if let Some(details) = app.resume_ui.details.get(id) {
        meta.push(message_word(details.message_count));
    }
    if app.resume_ui.found_in_text.contains(id) {
        meta.push("content match".into());
    }
    if let Some(note) = app.settings.tidy_notes.get(id) {
        meta.push(note.clone());
    }
    let agent = match entry.session.agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    };
    if let Some((_, Some(tag))) = app.settings.care.kept(agent, id) {
        meta.push(tag.label().to_lowercase());
    }
    let cost = app.live.statuses.get(id).and_then(|status| status.cost_usd);
    if let Some(cost) = cost.filter(|cost| *cost > 0.0) {
        meta.push(crate::format::format_usd(cost));
    }
    if let Some(pane) = open_pane(app, id) {
        meta.push(format!("open in pane {pane}"));
    }
    let title = row![
        container(ui::fit_line(
            look,
            Role::Body,
            Ink::Text,
            title_of(app, entry)
        ))
        .width(Length::Fill),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            ago(entry.session.modified)
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let words = column![
        title,
        ui::fit_line(look, Role::Secondary, Ink::Text3, meta.join(" · ")),
    ]
    .width(Length::Fill);
    let face = row![
        agent_mark(look, kind_of(entry.session.agent), app.settings.theme),
        words
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    let row = ui::press_row(
        look,
        container(face).padding(ui::tokens::SP1),
        selected,
        Msg::Resume(entry.clone()),
    );
    let select = Msg::Picker(PickerMsg::Select(index));
    ui::hover_area(row, select.clone(), select)
}

pub(super) fn message_word(count: usize) -> String {
    format!("{count} message{}", if count == 1 { "" } else { "s" })
}

fn foot(look: &Look, shown: &[&ResumeEntry]) -> Element<'static, Msg> {
    let projects: std::collections::HashSet<&str> =
        shown.iter().map(|entry| entry.folder.as_str()).collect();
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let count = if shown.is_empty() {
        String::new()
    } else {
        format!(
            "{} across {}",
            plural(shown.len(), "session"),
            plural(projects.len(), "project")
        )
    };
    container(row![
        ui::tc(look, Role::Secondary, Ink::Text3, count),
        Space::new().width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, "↑ ↓ move · Esc closes"),
    ])
    .padding([ui::tokens::SP2, ui::tokens::SP3])
    .into()
}
