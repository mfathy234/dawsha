//! The Tickets tab: one row per branch or run, with the person's own name and link for it.

use super::work::{act, nothing_here};
use super::work_rows::{
    card, item_row, meta_line, muted, projects_table, title_line, when, ProjectRow,
};
use crate::app::{App, Msg};
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::work_ui::{TicketEdit, WorkMsg as Wm, NAME_ID};
use dawsha_recap::work_dashboard::{WorkReport, WorkType};
use dawsha_recap::work_search::filter_work_tickets;
use dawsha_recap::work_summary::{type_label, work_duration};
use dawsha_recap::work_tickets::{work_tickets, WorkTicket};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

/// Tickets are never plain conversations.
const TYPES: [WorkType; 3] = [WorkType::Feature, WorkType::Bug, WorkType::Other];
const FOOT: &str = "One ticket per branch in a project, however many sessions it took. Chats on main or develop are not tickets. Give a ticket your own name or a link with Edit.";

fn tiles<'a>(look: &Look, tickets: &[WorkTicket]) -> Element<'a, Msg> {
    let mut parts: Vec<(usize, &str)> = TYPES
        .iter()
        .map(|kind| {
            let count = tickets.iter().filter(|t| t.kind == *kind).count();
            let noun = match (kind, count == 1) {
                (WorkType::Feature, true) => "feature",
                (WorkType::Feature, false) => "features",
                (WorkType::Bug, true) => "bug",
                (WorkType::Bug, false) => "bugs",
                (_, true) => "other change",
                (_, false) => "other changes",
            };
            (count, noun)
        })
        .filter(|(count, _)| *count > 0)
        .collect();
    let total = tickets.len();
    parts.push((total, if total == 1 { "ticket" } else { "tickets" }));
    let mut line = row![].spacing(ui::tokens::SP2).align_y(Vertical::Bottom);
    for (index, (count, noun)) in parts.into_iter().enumerate() {
        if index > 0 {
            line = line.push(ui::line(look, Role::Body, Ink::Text3, "·"));
        }
        line = line.push(
            row![
                ui::line(look, Role::DialogTitle, Ink::Text, count.to_string()),
                ui::line(look, Role::Body, Ink::Text3, noun.to_string()),
            ]
            .spacing(ui::tokens::SP1)
            .align_y(Vertical::Bottom),
        );
    }
    line.into()
}

fn projects<'a>(app: &App, look: &Look, tickets: &[WorkTicket]) -> Element<'a, Msg> {
    let mut groups: Vec<(&str, &str, Vec<&WorkTicket>)> = Vec::new();
    for ticket in tickets {
        match groups.iter_mut().find(|(id, ..)| *id == ticket.project_id) {
            Some((.., own)) => own.push(ticket),
            None => groups.push((&ticket.project_id, &ticket.project, vec![ticket])),
        }
    }
    groups.sort_by(|a, b| b.2.len().cmp(&a.2.len()).then_with(|| a.1.cmp(b.1)));
    let rows = groups
        .into_iter()
        .map(|(id, name, own)| {
            let mut cells: Vec<String> = TYPES
                .iter()
                .map(|kind| own.iter().filter(|t| t.kind == *kind).count().to_string())
                .collect();
            cells.push(own.len().to_string());
            cells.push(work_duration(own.iter().map(|t| t.active_ms).sum()));
            ProjectRow {
                id: id.to_string(),
                name: name.to_string(),
                cells,
            }
        })
        .collect();
    let mut heads = vec!["Project"];
    heads.extend(TYPES.iter().map(|kind| type_label(*kind)));
    heads.extend(["Tickets", "Time spent"]);
    card(
        look,
        "Per project".to_string(),
        None,
        projects_table(look, &heads, rows, app.work.project.as_deref()),
    )
}

fn form<'a>(app: &App, look: &Look, ticket: &WorkTicket, edit: &TicketEdit) -> Element<'a, Msg> {
    let name = ui::field(look, ticket.title.clone(), edit.name.clone())
        .label("Name")
        .height(ui::tokens::H_LG)
        .id(iced::widget::Id::new(NAME_ID))
        .width(Length::FillPortion(1))
        .on_input(|text| act(Wm::Name(text)))
        .on_submit(act(Wm::Save));
    let link = ui::field(
        look,
        "https://… (issue, work item or PR)",
        edit.link.clone(),
    )
    .label("Link")
    .height(ui::tokens::H_LG)
    .width(Length::FillPortion(2))
    .on_input(|text| act(Wm::Link(text)))
    .on_submit(act(Wm::Save));
    let mut actions = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
    if app.settings.ticket_notes.get(&ticket.key).is_some() {
        actions = actions.push(ui::btn(look, Kind::Ghost, "Clear").on_press(act(Wm::Clear)));
    }
    actions = actions
        .push(ui::btn(look, Kind::Ghost, "Cancel").on_press(act(Wm::CancelEdit)))
        .push(ui::btn(look, Kind::Primary, "Save").on_press(act(Wm::Save)));
    let mut form = column![row![name, link].spacing(ui::tokens::SP3)].spacing(ui::tokens::SP2);
    if let Some(error) = &edit.error {
        form = form.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    ui::on_escape_maybe(
        container(form.push(actions)).padding(Padding::from([ui::tokens::SP2, 0.0])),
        (!app.dialog_open()).then(|| act(Wm::CancelEdit)),
    )
}

fn ticket<'a>(app: &App, look: &Look, ticket: &WorkTicket, window: (i64, i64)) -> Element<'a, Msg> {
    let saved = app.settings.ticket_notes.get(&ticket.key);
    let name = saved
        .map(|(name, _)| name)
        .filter(|name| !name.is_empty())
        .unwrap_or(&ticket.title);
    let mut after = vec![(
        type_label(ticket.kind).to_string(),
        Role::Secondary,
        Ink::Text3,
    )];
    if app.work.project.is_none() {
        after.push((ticket.project.clone(), Role::Secondary, Ink::Text2));
    }
    if let Some(number) = &ticket.ticket {
        after.push((number.clone(), Role::MonoSm, Ink::Text3));
    }
    let mut head = row![container(title_line(look, name.to_string(), after)).width(Length::Fill)]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    if let Some((_, link)) = saved.filter(|(_, link)| !link.is_empty()) {
        let open = ui::link(
            look,
            "Open link ↗".to_string(),
            act(Wm::OpenLink(link.to_string())),
        );
        head = head.push(ui::tip_on(
            look,
            open,
            ui::fit_width(link, 420.0, Role::Secondary, None),
        ));
    }
    let editing = app.work.edit.as_ref().filter(|edit| edit.key == ticket.key);
    head = head.push(
        ui::btn(look, Kind::Ghost, "Edit")
            .size(ui::Size::Sm)
            .pressed(editing.is_some())
            .on_press(act(Wm::Edit(ticket.key.clone()))),
    );
    let sessions = ticket.items.len();
    let meta = [
        ticket.project.clone(),
        ticket
            .branch
            .clone()
            .unwrap_or_else(|| "Unknown branch".to_string()),
        format!("{sessions} session{}", if sessions == 1 { "" } else { "s" }),
        when(ticket.last_at),
        work_duration(ticket.active_ms),
    ]
    .join(" · ");
    let open = app.work.unfolded.contains(&ticket.key);
    let words = if sessions == 1 {
        "Show the session".to_string()
    } else {
        format!("Show the {sessions} sessions")
    };
    let unfold = ui::btn(look, Kind::Ghost, words)
        .size(ui::Size::Xs)
        .icon(if open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        })
        .on_press(act(Wm::Unfold(ticket.key.clone())));
    let mut block = column![
        head.height(Length::Fixed(ui::tokens::H_MD)),
        meta_line(look, meta),
    ]
    .spacing(ui::tokens::SP_H);
    if let Some(edit) = editing {
        block = block.push(form(app, look, ticket, edit));
    }
    block = block.push(unfold);
    if open {
        for item in &ticket.items {
            block = block.push(item_row(
                look,
                app.settings.theme,
                item,
                window,
                app.work.project.is_none(),
            ));
        }
    }
    container(block)
        .padding(Padding::from([ui::tokens::SP2, 0.0]))
        .width(Length::Fill)
        .into()
}

fn list<'a>(
    app: &App,
    look: &Look,
    tickets: &[WorkTicket],
    window: (i64, i64),
) -> Element<'a, Msg> {
    let all = app.work.project.is_some().then(|| {
        Element::from(
            ui::btn(look, Kind::Ghost, "All projects")
                .size(ui::Size::Sm)
                .on_press(act(Wm::Project(None))),
        )
    });
    let mut rows = column![];
    for (index, item) in tickets.iter().enumerate() {
        if index > 0 {
            rows = rows.push(ui::seam(look));
        }
        rows = rows.push(ticket(app, look, item, window));
    }
    card(
        look,
        format!("Tickets · {}", tickets.len()),
        all,
        rows.into(),
    )
}

/// The page while no ticket is listed, and why.
fn nothing<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let query = app.work.search.trim();
    let (title, sentence) = if !query.is_empty() {
        (
            "No matches",
            format!("No ticket matches “{}”.", ui::fit_text(query, 40)),
        )
    } else if app.work.project.is_some() {
        (
            "No tickets for this project",
            "It has none in this period.".to_string(),
        )
    } else {
        (
            "No tickets in this period",
            "Work on a feature or fix branch shows up here.".to_string(),
        )
    };
    nothing_here(app, look, title, sentence)
}

/// The Tickets tab under the filters.
pub(super) fn parts<'a>(app: &App, look: &Look, report: &WorkReport) -> Vec<Element<'a, Msg>> {
    let window = (report.start, report.end.min(crate::services::now_millis()));
    let all = work_tickets(&report.items, window.0, window.1);
    let note = |key: &str| app.settings.ticket_notes.get(key);
    let searched = filter_work_tickets(&all, &app.work.search, None, note);
    let tickets = filter_work_tickets(&searched, "", app.work.project.as_deref(), note);
    if tickets.is_empty() {
        return vec![nothing(app, look)];
    }
    vec![
        tiles(look, &tickets),
        projects(app, look, &searched),
        list(app, look, &tickets, window),
        muted(look, FOOT),
    ]
}
