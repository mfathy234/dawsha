//! What the Resume list draws for closed sessions: their actions, the rename field and the questions.

use super::resume::{age_group, millis};
use crate::app::resume_closed::{closed_of_project, is_closed, rename_id, Ask, ClosedMsg};
use crate::app::resume_picker::{title_of, PickerMsg};
use crate::app::{App, Msg, ResumeEntry};
use crate::care::Tag;
use crate::ui::{self, icons, IconSize, Ink, Lead, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{container, row, Space};
use iced::{Element, Length};

const MENU: f32 = 220.0;

pub(super) fn closed(message: ClosedMsg) -> Msg {
    Msg::Picker(PickerMsg::Closed(message))
}

/// The three dots of a closed session's row.
pub(super) fn more<'a>(look: &Look, entry: &ResumeEntry) -> Element<'a, Msg> {
    ui::icon_btn(
        look,
        icons::MORE,
        "Session actions",
        IconSize::Sm,
        false,
        Some(closed(ClosedMsg::Menu(entry.clone()))),
    )
}

/// The name field that stands where the row was while it is renamed.
pub(super) fn rename_field<'a>(look: &Look, typed: &str) -> Element<'a, Msg> {
    let field = ui::field(look, "Session name", typed.to_owned())
        .id(rename_id())
        .on_input(|text| closed(ClosedMsg::Name(text)))
        .on_submit(closed(ClosedMsg::SaveName));
    container(field).padding(ui::tokens::SP1).into()
}

/// "Clear N closed in project", when one project is chosen and has closed sessions.
pub(super) fn clear_button<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let (keys, project) = closed_of_project(app)?;
    let label = format!("Clear {} closed in {}", keys.len(), ui::isolate(&project));
    let button = ui::btn(look, ui::Kind::DangerQuiet, label)
        .size(ui::Size::Sm)
        .on_press(closed(ClosedMsg::Ask(Ask::Clear(keys, project))));
    Some(button.into())
}

fn menu<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (entry, at) = app.resume_ui.closed.menu.as_ref()?;
    let agent = crate::app::resume_picker::agent_id(entry.session.agent);
    let tagged = app
        .settings
        .care
        .kept(agent, &entry.session.id)
        .and_then(|(_, tag)| tag);
    let item = |label: String, checked: bool, press: ClosedMsg| {
        ui::menu_item(look, Lead::None, label, None, checked, Some(closed(press)))
    };
    let mut items = vec![
        item("Rename".into(), false, ClosedMsg::Rename(entry.clone())),
        item(
            "Copy session name".into(),
            false,
            ClosedMsg::CopyName(entry.clone()),
        ),
        ui::menu_separator(look),
    ];
    for tag in Tag::ALL {
        let label = format!("Tag as {}", tag.label());
        let press = ClosedMsg::Tag(entry.clone(), Some(tag));
        items.push(item(label, tagged == Some(tag), press));
    }
    if tagged.is_some() {
        let press = ClosedMsg::Tag(entry.clone(), None);
        items.push(item("Remove tag".into(), false, press));
    }
    items.push(ui::menu_separator(look));
    items.push(ui::menu_danger(
        look,
        "Remove from list",
        Some(closed(ClosedMsg::Ask(Ask::Remove(entry.clone())))),
    ));
    let tall = 34.0 * items.len() as f32 + 8.0;
    let x = at.x.min(app.window.width - MENU - ui::tokens::SP2).max(0.0);
    let y =
        at.y.min(app.window.height - tall - ui::tokens::SP2)
            .max(0.0);
    Some(ui::popup_layer(
        ui::menu(look, MENU, items),
        ui::Anchor::At(x, y),
        closed(ClosedMsg::CloseMenu),
    ))
}

/// The title, the sentence and the button of a question.
fn words(app: &App, ask: &Ask) -> (String, String, String, ui::Kind) {
    match ask {
        Ask::Remove(entry) => {
            let title = ui::isolate(&title_of(app, entry));
            let project = ui::isolate(&crate::recent::label(&entry.folder));
            (
                format!("Remove “{title}” from {project}?"),
                format!("This takes “{title}” off the closed list. The session stays on disk and can still be found with Resume. You can undo it right after."),
                format!("Remove {}", ui::fit_text(&title_of(app, entry), 28)),
                ui::Kind::Danger,
            )
        }
        Ask::Reopen(entries, day, project) => {
            let count = entries.len();
            let project = ui::isolate(project);
            (
                format!("Reopen {count} sessions in {project}?"),
                format!("This starts {count} closed sessions from {day} in {project}, one after another."),
                format!("Reopen {count} sessions"),
                ui::Kind::Primary,
            )
        }
        Ask::Clear(keys, project) => {
            let count = keys.len();
            let project = ui::isolate(project);
            let sessions = if count == 1 { "session" } else { "sessions" };
            (
                format!("Clear closed sessions in {project}?"),
                format!("This removes {count} {sessions} from the {project} list in the sidebar. The sessions stay on disk and can still be found with Resume."),
                format!("Clear {count} in {project}"),
                ui::Kind::Danger,
            )
        }
    }
}

fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let ask = app.resume_ui.closed.ask.as_ref()?;
    let (title, body, yes, kind) = words(app, ask);
    let text = ui::tc(look, Role::Secondary, Ink::Text2, body);
    let actions = vec![
        ui::btn(look, ui::Kind::Ghost, "Cancel")
            .on_press(closed(ClosedMsg::No))
            .into(),
        ui::btn(look, kind, yes)
            .on_press(closed(ClosedMsg::Yes))
            .into(),
    ];
    let frame = ui::dialog_frame(look, &title, text.into(), actions);
    Some(ui::dialog::dialog_layer(look, frame))
}

/// The open menu and question, to draw over the list.
pub(super) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    menu(app, look)
        .into_iter()
        .chain(dialog(app, look))
        .collect()
}

/// The day's heading, with "Reopen all" when its closed sessions are two or more of one project.
pub(super) fn group_head<'a>(
    app: &'a App,
    look: &Look,
    shown: &[&'a ResumeEntry],
    group: &'static str,
    today: i64,
) -> Element<'a, Msg> {
    let found: Vec<&ResumeEntry> = shown
        .iter()
        .copied()
        .filter(|entry| age_group(today, millis(entry.session.modified)) == group)
        .filter(|entry| is_closed(app, entry))
        .collect();
    let heading = ui::menu_group(look, group);
    let one_project = found.first().is_some_and(|first| {
        found
            .iter()
            .all(|entry| crate::recent::same(&entry.folder, &first.folder))
    });
    if found.len() < 2 || !one_project {
        return heading;
    }
    let project = crate::recent::label(&found[0].folder);
    let day = match group {
        "Today" => "today",
        "Yesterday" => "yesterday",
        "This week" => "this week",
        _ => "earlier",
    };
    let entries = found.into_iter().cloned().collect();
    let ask = Ask::Reopen(entries, day, project);
    row![
        container(heading).width(Length::Fill),
        ui::btn(look, ui::Kind::Ghost, "Reopen all")
            .size(ui::Size::Sm)
            .on_press(closed(ClosedMsg::Ask(ask))),
    ]
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn foot<'a>(app: &App, look: &Look, shown: &[&ResumeEntry]) -> Element<'a, Msg> {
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
    let mut line = row![ui::tc(look, Role::Secondary, Ink::Text3, count)]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center);
    if !app.resume_ui.closed.removed.is_empty() {
        line = line.push(
            ui::btn(look, ui::Kind::Ghost, "Undo remove")
                .size(ui::Size::Sm)
                .on_press(closed(ClosedMsg::Undo)),
        );
    }
    if let Some(clear) = clear_button(app, look) {
        line = line.push(clear);
    }
    line = line.push(Space::new().width(Length::Fill)).push(ui::tc(
        look,
        Role::Secondary,
        Ink::Text3,
        "↑ ↓ move · Esc closes",
    ));
    container(line)
        .padding([ui::tokens::SP2, ui::tokens::SP3])
        .into()
}
