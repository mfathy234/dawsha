//! The Inbox tab: what could be worked on, by where it comes from, and what is picked.

use super::{card, columns, send};
use crate::app::factory::{Ask, FactoryMsg};
use crate::app::{App, Msg};
use crate::inbox_items::{InboxMsg, Item, Source};
use crate::ui::tokens::{ICON_MD, SP1, SP2, SP3};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length, Padding};

/// The sources in the page's order, the four the person can switch first.
const SOURCES: [Source; 5] = [
    Source::Broken,
    Source::Review,
    Source::Story,
    Source::Note,
    Source::Agent,
];

fn inbox(message: InboxMsg) -> Msg {
    send(FactoryMsg::Inbox(message))
}

/// A group's icon, its ink and its name.
fn group_of(source: Source) -> (icons::Icon, Ink, &'static str) {
    match source {
        Source::Broken => (icons::CIRCLE_X, Ink::Danger, "Broken"),
        Source::Review => (icons::SPEECH, Ink::Working, "Asked in review"),
        Source::Story => (icons::STORY, Ink::Accent, "Stories for you"),
        Source::Note => (icons::SHEET, Ink::Needs, "Your notes"),
        Source::Agent => (icons::TOOL_AGENT, Ink::Text2, "From your agents"),
    }
}

/// The switch's words for a source the person can turn off.
fn switch_name(source: Source) -> Option<&'static str> {
    match source {
        Source::Broken => Some("Checks and builds"),
        Source::Review => Some("Pull request comments"),
        Source::Story => Some("Stories assigned to you"),
        Source::Note => Some("Notes and tasks"),
        Source::Agent => None,
    }
}

pub(super) fn tab<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.inbox;
    let mut list: Vec<Element<'a, Msg>> = state
        .problems
        .iter()
        .map(|(_, why)| ui::callout(look, ui::Severity::Warning, why.clone(), None))
        .collect();
    for source in SOURCES {
        let items: Vec<&Item> = state.items.iter().filter(|i| i.source == source).collect();
        if !items.is_empty() {
            list.push(group(app, look, source, &items));
        }
    }
    if state.items.is_empty() {
        list.push(if state.loading {
            container(ui::loading(look, "Collecting what could be worked on…"))
                .padding(SP3)
                .into()
        } else {
            ui::empty(
                look,
                "Nothing waits to be worked on",
                "Broken builds, review comments, your stories and your notes show here.",
                Vec::new(),
            )
        });
    }
    let side = vec![picked(app, look), sources(app, look)];
    columns(app, look, list, side)
}

fn group<'a>(app: &App, look: &Look, source: Source, items: &[&Item]) -> Element<'a, Msg> {
    let (icon, ink, name) = group_of(source);
    let head = row![
        ui::icon_ink(look, icon, ICON_MD, ink),
        ui::line(look, Role::Body, Ink::Text3, name),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut rows = Column::new().push(container(head).padding(Padding {
        top: 0.0,
        right: SP3,
        bottom: SP1,
        left: SP3,
    }));
    for item in items {
        rows = rows.push(item_row(app, look, item));
    }
    rows.padding(Padding::ZERO.bottom(SP1)).into()
}

fn item_row<'a>(app: &App, look: &Look, item: &Item) -> Element<'a, Msg> {
    let on = app.inbox.picked.contains(&item.key);
    let mut place = crate::cli::project_name(app, &item.project);
    if let Some(more) = &item.place {
        place = format!("{place}, {more}");
    }
    let words = column![
        ui::tc(look, Role::Label, Ink::Text, item.title.clone()).width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, place).width(Length::Fill),
    ]
    .width(Length::Fill);
    let face = row![
        ui::factory::tick(look, on),
        words,
        ui::line(look, Role::Secondary, Ink::Text3, item.when.clone()),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center);
    let pick = ui::factory::pick_row(look, on, face, inbox(InboxMsg::Pick(item.key.clone())));
    if item.source != Source::Agent {
        return pick;
    }
    let remove = ui::icon_btn(
        look,
        icons::CLOSE_SMALL,
        "Remove from the inbox",
        ui::IconSize::Sm,
        false,
        Some(send(FactoryMsg::Ask(Ask::RemoveItem(item.key.clone())))),
    );
    row![pick, remove]
        .spacing(SP1)
        .align_y(Alignment::Center)
        .into()
}

/// "3 picked": how many each project has, and the one button that plans them.
fn picked<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let projects = app.inbox.per_project();
    let all: usize = projects.iter().map(|(_, count)| count).sum();
    let Some((first, count)) = projects.first() else {
        let hint = ui::tc(look, Role::Body, Ink::Text3, "Tick what you want done.");
        return card(look, "Nothing picked", vec![hint.into()]);
    };
    let mut parts: Vec<Element<'a, Msg>> = projects
        .iter()
        .map(|(folder, count)| {
            row![
                ui::tc(
                    look,
                    Role::Body,
                    Ink::Text,
                    crate::cli::project_name(app, folder)
                )
                .width(Length::Fill),
                ui::line(look, Role::Body, Ink::Text3, format!("{count} to do")),
            ]
            .spacing(SP2)
            .into()
        })
        .collect();
    let mut note =
        "One run for each project. You see the plan and agree before anything starts.".to_owned();
    if projects.len() > 1 {
        note.push_str(&format!(
            " It starts with {}; the rest stays ticked.",
            crate::cli::project_name(app, first)
        ));
    }
    parts.push(ui::tc(look, Role::Secondary, Ink::Text3, note).into());
    let plan = match count {
        1 => "Plan this".to_owned(),
        count => format!("Plan these {count}"),
    };
    parts.push(
        row![
            ui::btn(look, Kind::Primary, plan).on_press(inbox(InboxMsg::Plan)),
            ui::btn(look, Kind::Ghost, "Clear").on_press(inbox(InboxMsg::Clear)),
        ]
        .spacing(SP2)
        .into(),
    );
    card(look, &format!("{all} picked"), parts)
}

fn sources<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let rows = SOURCES
        .into_iter()
        .filter_map(|source| Some((source, switch_name(source)?)))
        .map(|(source, name)| {
            let on = crate::app::orch_inbox::source_on(app, source);
            row![
                ui::tc(look, Role::Body, Ink::Text, name).width(Length::Fill),
                Space::new().width(SP2),
                ui::switch::switch(look, on, move |on| inbox(InboxMsg::Source(source, on))),
            ]
            .align_y(Alignment::Center)
            .into()
        })
        .collect();
    card(look, "Collected from", rows)
}
