//! The Skills tab: Dawsha skill actions, provider filters, search and installed item rows.

use crate::app::{App, Msg};
use crate::panel::SkillsState;
use crate::skills_service::SkillOp;
use crate::skills_view::{self, SkillFilter, SkillKind};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle, Tone};
use dawsha_skills::SkillEntry;
use iced::alignment::Alignment;
use iced::widget::{column, row, Column, Space};
use iced::{Element, Length};

/// The body of the Skills tab.
pub(super) fn skills_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.skills;
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &state.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if let Some(message) = &state.message {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Text2, message.clone()));
    }
    body = body
        .push(dawsha_block(state, &look))
        .push(kind_row(state, &look))
        .push(filter_row(state, &look))
        .push(search_box(state, &look))
        .push(toolbar(state, &look));
    match &state.entries {
        None if state.busy => {
            body = body.push(ui::loading(&look, "Scanning installed skills and agents…"))
        }
        None => {}
        Some(entries) => body = body.push(list(state, entries, &look)),
    }
    body.into()
}

/// The Remove question for the Dawsha skill, drawn over the window while it is open.
pub(super) fn remove_dialog<'a>(state: &SkillsState, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let consequence = format!(
        "will be deleted from {} (skills/dawsha/SKILL.md). Agents stop knowing the dawsha agent commands. Your other skills stay.",
        skills_view::installed_agents(state.status.as_ref())
    );
    ui::dialog_layer(
        &look,
        ui::confirm(
            &look,
            ui::Verb::Remove,
            "skill",
            "dawsha",
            &consequence,
            Msg::ConfirmRemoveSkill,
            Msg::CancelRemoveSkill,
        ),
    )
}

/// The question before files that differ are written over, naming them.
pub(super) fn replace_dialog<'a>(state: &SkillsState, p: Palette) -> Option<Element<'a, Msg>> {
    let (first, others) = state.replace.split_first()?;
    let look = Look::new(p);
    let mut consequence = format!(
        "at {} differs from Dawsha's copy. Replacing it loses what you changed in it.",
        first.display()
    );
    for other in others {
        consequence.push_str(&format!(" The same goes for {}.", other.display()));
    }
    Some(ui::dialog_layer(
        &look,
        ui::confirm(
            &look,
            ui::Verb::Overwrite,
            "file",
            "SKILL.md",
            &consequence,
            Msg::ConfirmReplaceSkill,
            Msg::CancelReplaceSkill,
        ),
    ))
}

fn dawsha_block(state: &SkillsState, look: &Look) -> Element<'static, Msg> {
    let status = state.status.as_ref();
    let installed = status.is_some_and(skills_view::skill_installed);
    let current = status.is_some_and(skills_view::skill_current);
    let install_label = match (installed, current) {
        (false, _) => "Install skill",
        (true, true) => "Installed",
        (true, false) => "Update skill",
    };
    let install = ui::btn(look, Kind::Primary, install_label).on_press_maybe(
        (!state.busy && !(installed && current))
            .then_some(Msg::ChangeDawshaSkill(SkillOp::Install)),
    );
    let mut actions = row![install]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if installed {
        actions = actions.push(
            ui::btn(look, Kind::DangerQuiet, "Remove…")
                .on_press_maybe((!state.busy).then_some(Msg::AskRemoveSkill)),
        );
    }
    let summary = status
        .map(skills_view::install_summary)
        .unwrap_or_else(|| "Checking what is installed…".to_string());
    ui::card_headed(
        look,
        "Dawsha skill",
        vec![ui::chip(
            look,
            if installed { Tone::Done } else { Tone::Muted },
            install_label,
        )
        .into()],
        column![
            ui::t(
                look,
                Role::Body,
                "The Dawsha skill teaches an agent the commands."
            ),
            ui::t(look, Role::Secondary, summary),
            actions,
        ]
        .spacing(ui::tokens::SP2),
    )
    .into()
}

fn kind_row(state: &SkillsState, look: &Look) -> Element<'static, Msg> {
    ui::segmented(
        look,
        SegStyle::Accent,
        false,
        vec![
            ui::segment(
                SkillKind::Skill.label(),
                state.kind == SkillKind::Skill,
                Msg::SetSkillKind(SkillKind::Skill),
            ),
            ui::segment(
                SkillKind::Agent.label(),
                state.kind == SkillKind::Agent,
                Msg::SetSkillKind(SkillKind::Agent),
            ),
        ],
    )
}

fn filter_row(state: &SkillsState, look: &Look) -> Element<'static, Msg> {
    let items = SkillFilter::ALL
        .into_iter()
        .map(|filter| {
            ui::segment(
                filter.label(),
                state.filter == filter,
                Msg::SetSkillFilter(filter),
            )
        })
        .collect();
    row![ui::segmented(look, SegStyle::Quiet, true, items)]
        .wrap()
        .into()
}

fn search_box(state: &SkillsState, look: &Look) -> Element<'static, Msg> {
    ui::field(
        look,
        "Search by name, path or project",
        state.search.clone(),
    )
    .search()
    .on_input(Msg::SearchSkills)
    .into()
}

fn toolbar(state: &SkillsState, look: &Look) -> Element<'static, Msg> {
    let shown = visible_of(state);
    let ids: Vec<String> = shown.iter().map(|entry| entry.id.clone()).collect();
    let label = skills_view::export_label(shown.len(), state.kind, state.filter);
    row![
        ui::btn(look, Kind::Default, label)
            .on_press_maybe((!state.busy && !ids.is_empty()).then_some(Msg::ExportSkills(ids))),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Refresh")
            .on_press_maybe((!state.busy).then_some(Msg::ReadSkills)),
    ]
    .wrap()
    .into()
}

fn visible_of(state: &SkillsState) -> Vec<SkillEntry> {
    state.entries.as_ref().map_or_else(Vec::new, |entries| {
        skills_view::visible(entries, state.kind, state.filter, &state.search)
    })
}

fn list(state: &SkillsState, entries: &[SkillEntry], look: &Look) -> Column<'static, Msg> {
    let shown = skills_view::visible(entries, state.kind, state.filter, &state.search);
    let mut list = Column::new().spacing(ui::tokens::SP2);
    if shown.is_empty() {
        return list.push(ui::empty_line(
            look,
            skills_view::empty_line(state.kind, state.filter, &state.search),
        ));
    }
    for entry in &shown {
        list = list.push(skill_row(entry, state.busy, look));
    }
    list
}

fn skill_row(entry: &SkillEntry, busy: bool, look: &Look) -> Element<'static, Msg> {
    let path = entry.path.display().to_string();
    let mut row = ui::list_row(look, entry.name.clone())
        .secondary(format!(
            "{} · {}",
            entry.description.as_deref().unwrap_or_default(),
            skills_view::meta_line(entry)
        ))
        .meta(path_line(entry));
    if entry.linked {
        row = row.trailing(ui::chip(look, Tone::Accent, "Linked"));
    }
    let actions = row![
        ui::btn(look, Kind::Ghost, "Open")
            .on_press_maybe((!busy).then_some(Msg::OpenSkill(entry.id.clone()))),
        ui::btn(look, Kind::Ghost, "Copy path").on_press(Msg::CopySkillPath(path)),
        ui::btn(look, Kind::Ghost, "Export")
            .on_press_maybe((!busy).then_some(Msg::ExportSkill(entry.id.clone()))),
    ]
    .spacing(ui::tokens::SP1)
    .wrap();
    row = row.trailing(actions);
    row.into()
}

fn path_line(entry: &SkillEntry) -> String {
    match &entry.link_target {
        Some(target) => format!("{} → {}", entry.path.display(), target.display()),
        None => entry.path.display().to_string(),
    }
}
