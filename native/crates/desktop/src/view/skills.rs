//! The Skills tab: the Dawsha skill with its Install and Remove actions, then the installed skills and agents with their
//! provider filter, search, export and per-row actions. The Remove question is drawn as a dialog over the window.

use super::dialogs::modal;
use super::panel::note;
use super::widgets::{bold, control, segment};
use crate::app::{App, Msg};
use crate::panel::SkillsState;
use crate::skills_service::SkillOp;
use crate::skills_view::{self, SkillFilter, SkillKind};
use crate::theme::{Palette, RADIUS_CONTROL};
use dawsha_skills::SkillEntry;
use iced::widget::{button, column, container, row, text, text_input, Column, Space};
use iced::{Background, Border, Element, Length, Padding};

/// The body of the Skills tab.
pub(super) fn skills_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.panel.skills;
    let mut body = Column::new().spacing(12);
    if let Some(error) = &state.error {
        body = body.push(text(error.clone()).size(12).color(p.err));
    }
    if let Some(message) = &state.message {
        body = body.push(text(message.clone()).size(12).color(p.text2));
    }
    body = body.push(dawsha_block(state, p));
    body = body.push(kind_row(state, p));
    body = body.push(filter_row(state, p));
    body = body.push(search_box(state, p));
    body = body.push(toolbar(state, p));
    match &state.entries {
        None if state.busy => body = body.push(note("Scanning installed skills and agents…", p)),
        None => {}
        Some(entries) => body = body.push(list(state, entries, p)),
    }
    body.into()
}

/// The Remove question for the Dawsha skill, drawn over the window while it is open.
pub(super) fn remove_dialog<'a>(state: &SkillsState, p: Palette) -> Element<'a, Msg> {
    let action = button(text("Remove the dawsha skill").size(13).font(bold()))
        .padding(Padding::from([5.0, 12.0]))
        .style(move |_, status| super::widgets::danger(p, status))
        .on_press(Msg::ConfirmRemoveSkill);
    let body = format!(
        "This deletes the Dawsha skill (skills/dawsha/SKILL.md) from {}. Agents stop knowing the dawsha agent commands. Your other skills stay.",
        skills_view::installed_agents(state.status.as_ref())
    );
    let card = column![
        text("Remove the dawsha skill?")
            .size(16)
            .font(bold())
            .color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelRemoveSkill),
            action,
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(440.0));
    modal(card, p)
}

fn dawsha_block(state: &SkillsState, p: Palette) -> Element<'_, Msg> {
    let status = state.status.as_ref();
    let installed = status.is_some_and(skills_view::skill_installed);
    let current = status.is_some_and(skills_view::skill_current);
    let install_label = match (installed, current) {
        (false, _) => "Install skill",
        (true, true) => "Installed",
        (true, false) => "Update skill",
    };
    let install = button(text(install_label).size(12))
        .padding(Padding::from([3.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe(
            (!state.busy && !(installed && current))
                .then_some(Msg::ChangeDawshaSkill(SkillOp::Install)),
        );
    let mut line = row![
        text("The Dawsha skill teaches an agent the commands.")
            .size(12)
            .color(p.text2)
            .width(Length::Fill),
        install,
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    if installed {
        line = line.push(
            button(text("Remove…").size(12))
                .padding(Padding::from([3.0, 10.0]))
                .style(move |_, status| control(p, status, false))
                .on_press_maybe((!state.busy).then_some(Msg::AskRemoveSkill)),
        );
    }
    let summary = status
        .map(skills_view::install_summary)
        .unwrap_or_else(|| "Checking what is installed…".to_string());
    column![line, text(summary).size(11).color(p.text3)]
        .spacing(6)
        .into()
}

fn kind_row(state: &SkillsState, p: Palette) -> Element<'_, Msg> {
    row![
        segment(
            SkillKind::Skill.label(),
            state.kind == SkillKind::Skill,
            Msg::SetSkillKind(SkillKind::Skill),
            p
        ),
        segment(
            SkillKind::Agent.label(),
            state.kind == SkillKind::Agent,
            Msg::SetSkillKind(SkillKind::Agent),
            p
        ),
    ]
    .spacing(6)
    .into()
}

fn filter_row(state: &SkillsState, p: Palette) -> Element<'_, Msg> {
    let mut filters = row![].spacing(6);
    for filter in SkillFilter::ALL {
        filters = filters.push(segment(
            filter.label(),
            state.filter == filter,
            Msg::SetSkillFilter(filter),
            p,
        ));
    }
    filters.into()
}

fn search_box(state: &SkillsState, p: Palette) -> Element<'_, Msg> {
    text_input("Search by name, path or project", &state.search)
        .on_input(Msg::SearchSkills)
        .size(12)
        .padding(Padding::from([5.0, 8.0]))
        .style(move |_, _| text_input::Style {
            background: Background::Color(p.well),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_CONTROL.into(),
            },
            icon: p.text3,
            placeholder: p.text3,
            value: p.text,
            selection: p.selection,
        })
        .into()
}

fn toolbar(state: &SkillsState, p: Palette) -> Element<'_, Msg> {
    let shown = visible_of(state);
    let ids: Vec<String> = shown.iter().map(|entry| entry.id.clone()).collect();
    let label = skills_view::export_label(shown.len(), state.kind, state.filter);
    let export = button(text(label).size(12))
        .padding(Padding::from([3.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((!state.busy && !ids.is_empty()).then_some(Msg::ExportSkills(ids)));
    let refresh = button(text("Refresh").size(12))
        .padding(Padding::from([3.0, 10.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe((!state.busy).then_some(Msg::ReadSkills));
    row![export, Space::new().width(Length::Fill), refresh]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .into()
}

fn visible_of(state: &SkillsState) -> Vec<SkillEntry> {
    state.entries.as_ref().map_or_else(Vec::new, |entries| {
        skills_view::visible(entries, state.kind, state.filter, &state.search)
    })
}

fn list(state: &SkillsState, entries: &[SkillEntry], p: Palette) -> Column<'static, Msg> {
    let shown = skills_view::visible(entries, state.kind, state.filter, &state.search);
    let mut list = Column::new().spacing(8);
    if shown.is_empty() {
        return list.push(
            text(skills_view::empty_line(state.kind, &state.search))
                .size(12)
                .color(p.text2),
        );
    }
    for entry in &shown {
        list = list.push(skill_row(entry, state.busy, p));
    }
    list
}

fn skill_row(entry: &SkillEntry, busy: bool, p: Palette) -> Element<'static, Msg> {
    let mut head = row![text(entry.name.clone()).size(13).color(p.text)]
        .spacing(6)
        .align_y(iced::Alignment::Center);
    if entry.linked {
        head = head.push(text("Linked").size(11).color(p.accent));
    }
    let mut details = column![head].spacing(3);
    if let Some(description) = &entry.description {
        details = details.push(text(description.clone()).size(11).color(p.text2));
    }
    details = details.push(text(skills_view::meta_line(entry)).size(11).color(p.text3));
    details = details.push(text(path_line(entry)).size(11).color(p.text3));
    let path = entry.path.display().to_string();
    let actions = row![
        button(text("Copy path").size(12))
            .padding(Padding::from([3.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::CopySkillPath(path)),
        button(text("Export").size(12))
            .padding(Padding::from([3.0, 10.0]))
            .style(move |_, status| control(p, status, false))
            .on_press_maybe((!busy).then_some(Msg::ExportSkill(entry.id.clone()))),
    ]
    .spacing(6);
    container(column![details, actions].spacing(8))
        .padding(Padding::from([8.0, 10.0]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.surface)),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_CONTROL.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn path_line(entry: &SkillEntry) -> String {
    match &entry.link_target {
        Some(target) => format!("{} → {}", entry.path.display(), target.display()),
        None => entry.path.display().to_string(),
    }
}
