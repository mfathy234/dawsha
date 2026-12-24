//! The note, snooze, spending limit, project settings and pause dialogs, and the spending warning.

use super::care_rows::care;
use super::rows::send;
use crate::app::care::{CareMsg, Dialog, NOTE_ID};
use crate::app::project_care::{self, Dialog as ProjectDialog, ProjectMsg, AMOUNT_ID};
use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Msg};
use crate::care::{note_stamp, SnoozeChoice, NOTE_MAX};
use crate::frame::model::{project_color, PROJECT_COLORS};
use crate::frame::project::Project;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Row};
use iced::{Alignment, Element, Length};

fn project_msg(msg: ProjectMsg) -> Msg {
    send(SidebarMsg::Project(msg))
}

fn cancel<'a>(look: &Look, label: &'static str) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, label)
        .on_press(send(SidebarMsg::Cancel))
        .into()
}

fn framed<'a>(
    look: &Look,
    title: String,
    body: Element<'a, Msg>,
    actions: Vec<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    ui::dialog::dialog_layer(look, ui::dialog_frame(look, title, body, actions))
}

/// The dialogs and the warning to draw over the window.
pub(super) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    let mut layers = Vec::new();
    match &app.sidebar.care.dialog {
        Some(Dialog::Note { session, text }) => layers.extend(note(app, look, *session, text)),
        Some(Dialog::Snooze { session, checks }) => {
            layers.extend(snooze(app, look, *session, *checks));
        }
        None => {}
    }
    match &app.sidebar.project_care.dialog {
        Some(ProjectDialog::Amount { project, text }) => {
            layers.extend(find(app, project).map(|p| amount(look, &p, text)));
        }
        Some(ProjectDialog::Period {
            project,
            amount_usd,
        }) => {
            layers.extend(find(app, project).map(|p| period(look, &p, *amount_usd)));
        }
        Some(ProjectDialog::Settings { project, detected }) => {
            layers.extend(find(app, project).map(|p| settings(app, look, &p, detected.as_deref())));
        }
        Some(ProjectDialog::Pause { project }) => {
            layers.extend(match project {
                Some(id) => find(app, id).map(|p| pause(app, look, Some(&p))),
                None => Some(pause(app, look, None)),
            });
        }
        None => {}
    }
    layers.extend(notice(app, look));
    layers
}

fn find(app: &App, id: &str) -> Option<Project> {
    crate::app::sidebar::projects(app)
        .into_iter()
        .find(|p| p.id == id)
}

fn title_of(app: &App, session: u64) -> Option<(&str, Option<&crate::care::Note>)> {
    let pane = app.panes.iter().find(|p| p.snapshot.session.0 == session)?;
    Some((pane.name.as_str(), pane.mine.note.as_ref()))
}

fn note<'a>(app: &App, look: &Look, session: u64, text: &str) -> Option<Element<'a, Msg>> {
    let (title, old) = title_of(app, session)?;
    let help = match old {
        Some(note) => {
            let now = crate::app::care::now_millis();
            let stamp = note_stamp(note.at, now);
            format!("Written {stamp}. Clear the text to remove it.")
        }
        None => "Shown as \"Next: …\" in the tooltip, the inbox and when you resume.".into(),
    };
    let long = text.chars().count() > NOTE_MAX;
    let field = ui::field(look, "What to do next", text)
        .on_input(|typed| care(CareMsg::NoteText(typed)))
        .on_submit(care(CareMsg::NoteSave))
        .label(format!("Next step for {}", ui::fit_text(title, 30)))
        .help(help)
        .error(long.then(|| format!("Use at most {NOTE_MAX} characters.")))
        .id(NOTE_ID.into());
    let save = (!long).then(|| care(CareMsg::NoteSave));
    let title = if old.is_some() {
        "Edit note"
    } else {
        "Add note"
    };
    Some(framed(
        look,
        title.into(),
        field.into(),
        vec![
            cancel(look, "Cancel"),
            ui::btn(look, Kind::Primary, "Save")
                .on_press_maybe(save)
                .into(),
        ],
    ))
}

fn snooze<'a>(app: &App, look: &Look, session: u64, checks: bool) -> Option<Element<'a, Msg>> {
    let (title, _) = title_of(app, session)?;
    let mut body = column![ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        "It leaves the tabs and the sidebar, and comes back by itself. It comes back early if it needs you."
    )]
    .spacing(ui::tokens::SP1);
    let choices = [
        Some(SnoozeChoice::Hour),
        Some(SnoozeChoice::Tomorrow),
        checks.then_some(SnoozeChoice::Checks),
        Some(SnoozeChoice::Needs),
    ];
    for choice in choices.into_iter().flatten() {
        body = body.push(ui::menu_item(
            look,
            ui::Lead::None,
            choice.label(),
            None,
            false,
            Some(care(CareMsg::SnoozeFor(session, choice))),
        ));
    }
    Some(framed(
        look,
        format!("Snooze {}", ui::fit_text(title, 28)),
        body.into(),
        vec![cancel(look, "Cancel")],
    ))
}

fn amount<'a>(look: &Look, project: &Project, text: &str) -> Element<'a, Msg> {
    let bad = !text.trim().is_empty() && project_care::parse_amount(text).is_none();
    let field = ui::field(look, "20", text)
        .on_input(|typed| project_msg(ProjectMsg::AmountText(typed)))
        .on_submit(project_msg(ProjectMsg::AmountNext))
        .label("Amount in US dollars")
        .help("Dawsha warns at 80% and again at 100%. It counts the cost Claude Code reports. Leave empty for no limit.")
        .error(bad.then(|| "Type an amount like 20 or 12.50.".to_string()))
        .id(AMOUNT_ID.into());
    let next = (!bad).then(|| project_msg(ProjectMsg::AmountNext));
    framed(
        look,
        format!("Spending limit for {}", ui::fit_text(&project.name, 24)),
        field.into(),
        vec![
            cancel(look, "Cancel"),
            ui::btn(look, Kind::Primary, "Next")
                .on_press_maybe(next)
                .into(),
        ],
    )
}

fn period<'a>(look: &Look, project: &Project, amount_usd: f64) -> Element<'a, Msg> {
    let body = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        "Count spending per day or per week? Weeks start on Monday.",
    );
    framed(
        look,
        format!(
            "{} for {}",
            project_care::dollars(amount_usd),
            ui::fit_text(&project.name, 24)
        ),
        body.into(),
        vec![
            cancel(look, "Cancel"),
            ui::btn(look, Kind::Default, "Per week")
                .on_press(project_msg(ProjectMsg::PeriodPicked(true)))
                .into(),
            ui::btn(look, Kind::Primary, "Per day")
                .on_press(project_msg(ProjectMsg::PeriodPicked(false)))
                .into(),
        ],
    )
}

/// A labelled line of the settings dialog.
fn setting<'a>(look: &Look, label: &'static str, value: Element<'a, Msg>) -> Element<'a, Msg> {
    row![
        container(ui::line(look, Role::Secondary, Ink::Text3, label)).width(Length::Fixed(72.0)),
        container(value).width(Length::Fill)
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center)
    .into()
}

fn settings<'a>(
    app: &App,
    look: &Look,
    project: &Project,
    detected: Option<&str>,
) -> Element<'a, Msg> {
    let id = project.id.clone();
    let path = super::icon_of(app, &project.folder);
    let chosen = super::recent_of(app, &project.folder)
        .is_some_and(|folder| app.settings.project_icons.contains_key(folder));
    let source = match detected {
        _ if path.is_none() => "Initials".to_string(),
        _ if chosen => "Your image".to_string(),
        Some(found) => format!("Found in {found}"),
        None => "Picture found in the folder".to_string(),
    };
    let color = project_color(&project.name, project.color.as_deref());
    let tile = ui::frame::project_tile(
        look,
        crate::frame::model::monogram(&project.name),
        path,
        color,
        false,
    );
    let mut icon = column![row![tile, ui::line(look, Role::Body, Ink::Text, source)]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)]
    .spacing(ui::tokens::SP2);
    // The icon actions work on the folder's recent entry.
    if super::recent_of(app, &project.folder).is_some() {
        let action = |label: &'static str, msg: ProjectMsg| {
            ui::btn(look, Kind::Default, label)
                .size(ui::Size::Sm)
                .on_press(project_msg(msg))
        };
        icon = icon.push(
            row![
                action("Choose image…", ProjectMsg::ChooseIcon(id.clone())),
                action("Use detected", ProjectMsg::DetectedIcon(id.clone())),
                action("Use initials", ProjectMsg::Initials(id.clone())),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    let swatches = Row::with_children(PROJECT_COLORS.iter().map(|&choice| {
        let pick = project_msg(ProjectMsg::Colour(id.clone(), choice));
        ui::tags::color_dot(look, choice, choice == color, pick)
    }))
    .spacing(ui::tokens::SP1);
    let name = ui::fit_line(look, Role::Body, Ink::Text, project.name.clone());
    let body = column![
        setting(look, "Name", name),
        setting(look, "Icon", icon.into()),
        setting(look, "Colour", swatches.into()),
    ]
    .spacing(ui::tokens::SP4);
    framed(
        look,
        "Project settings".into(),
        body.into(),
        vec![ui::btn(look, Kind::Primary, "Done")
            .on_press(send(SidebarMsg::Cancel))
            .into()],
    )
}

fn pause<'a>(app: &App, look: &Look, project: Option<&Project>) -> Element<'a, Msg> {
    let count = project_care::working(app, project.map(|p| p.id.as_str())).len();
    let sessions = if count == 1 { "session" } else { "sessions" };
    let place = project.map_or_else(String::new, |p| format!(" in {}", p.name));
    let body = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        format!(
            "Each working agent{place} gets Esc and stops its current turn. The sessions stay open, so you can send a new message to carry on."
        ),
    );
    framed(
        look,
        format!("Interrupt {count} working {sessions}?"),
        body.into(),
        vec![
            cancel(look, "Cancel"),
            ui::btn(look, Kind::Danger, format!("Interrupt {count} {sessions}"))
                .on_press(project_msg(ProjectMsg::Pause))
                .into(),
        ],
    )
}

/// The room left under the spending warning.
const NOTICE_LIFT: f32 = 92.0;

/// The spending warning, in the bottom corner until closed.
fn notice<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let (project, words, reached) = app.sidebar.project_care.notice.clone()?;
    let mut actions = Vec::new();
    if reached {
        actions.push(
            ui::btn(look, Kind::Default, "Pause agents")
                .size(ui::Size::Sm)
                .on_press(project_msg(ProjectMsg::AskPause(project)))
                .into(),
        );
    }
    let toast = ui::menu::toast(
        look,
        ui::Severity::Warning,
        words,
        actions,
        project_msg(ProjectMsg::DismissNotice),
    );
    Some(
        container(toast)
            // Above the corner the companion sits in.
            .padding(iced::Padding {
                bottom: NOTICE_LIFT,
                ..iced::Padding::from(ui::tokens::SP4)
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .into(),
    )
}
