//! The Skills page: installed skills and agent definitions. It reads the same state as the side panel's Skills tab.

use crate::app::{App, Msg};
use crate::panel::SkillsState;
use crate::skills_view::{self, SkillFilter, SkillKind};
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP3, SP4, SP5, SP7, SP8};
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_skills::SkillEntry;
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Padding};

const LIST: f32 = 1050.0;
const SEARCH: f32 = 360.0;
/// Under this width the search takes a line under the filters.
const SEARCH_UNDER: f32 = 700.0;

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.skills;
    let refresh = ui::btn(&look, Kind::Ghost, "Refresh")
        .on_press_maybe((!state.busy).then_some(Msg::ReadSkills));
    let head = ui::page_head(
        &look,
        "Skills",
        "Skills and agent definitions installed on this machine or in your projects.",
        vec![refresh.into()],
    );
    let shown = state
        .entries
        .as_deref()
        .map(|entries| skills_view::visible(entries, state.kind, state.filter, &state.search));
    let mut body = column![
        kinds(state, &look),
        toolbar(
            state,
            &look,
            shown.as_deref(),
            app.grid_area().w - 2.0 * SP7
        )
    ]
    .spacing(SP3);
    if let Some(error) = &state.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if let Some(message) = &state.message {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Text2, message.clone()));
    }
    match &shown {
        None if state.busy => {
            body = body.push(ui::loading(&look, "Scanning installed skills and agents…"))
        }
        None => {}
        Some(entries) if entries.is_empty() => {
            body = body.push(ui::empty_line(
                &look,
                skills_view::empty_line(state.kind, state.filter, &state.search),
            ))
        }
        Some(entries) => {
            body = body.push(
                Column::with_children(entries.iter().map(|entry| card(entry, state.busy, &look)))
                    .spacing(SP3),
            )
        }
    }
    let body = container(body)
        .max_width(LIST + 2.0 * SP7)
        .padding(Padding {
            top: SP5,
            right: SP7,
            bottom: SP8,
            left: SP7,
        });
    ui::scroll(&look, column![head, body])
}

fn kinds(state: &SkillsState, look: &Look) -> Element<'static, Msg> {
    let tabs = [SkillKind::Skill, SkillKind::Agent]
        .into_iter()
        .map(|kind| ui::tab(kind.label(), state.kind == kind, Msg::SetSkillKind(kind)))
        .collect();
    ui::tabs(look, false, tabs)
}

fn toolbar(
    state: &SkillsState,
    look: &Look,
    shown: Option<&[SkillEntry]>,
    width: f32,
) -> Element<'static, Msg> {
    let mut filters = row![].spacing(SP1);
    for filter in SkillFilter::ALL {
        let kind = if state.filter == filter {
            Kind::Default
        } else {
            Kind::Ghost
        };
        filters =
            filters.push(ui::btn(look, kind, filter.label()).on_press(Msg::SetSkillFilter(filter)));
    }
    let search = container(
        ui::field(
            look,
            "Search by name, path or project",
            state.search.clone(),
        )
        .on_input(Msg::SearchSkills),
    )
    .max_width(SEARCH);
    let ids: Vec<String> = shown
        .unwrap_or_default()
        .iter()
        .map(|entry| entry.id.clone())
        .collect();
    let export = ui::btn(
        look,
        Kind::Default,
        skills_view::export_label(ids.len(), state.kind, state.filter),
    )
    .on_press_maybe((!state.busy && !ids.is_empty()).then_some(Msg::ExportSkills(ids)));
    if width < SEARCH_UNDER {
        return column![
            row![filters, export].spacing(SP3).align_y(Vertical::Center),
            search
        ]
        .spacing(SP3)
        .into();
    }
    row![filters, search, export]
        .spacing(SP3)
        .align_y(Vertical::Center)
        .into()
}

fn card(entry: &SkillEntry, busy: bool, look: &Look) -> Element<'static, Msg> {
    let mut name = row![
        ui::tc(look, Role::CardTitle, Ink::Text, ui::ltr(&entry.name))
            .wrapping(Wrapping::WordOrGlyph)
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    if entry.linked {
        name = name.push(ui::chip(look, Tone::Accent, "Linked"));
    }
    let name = name.wrap();
    let path = entry.path.display().to_string();
    let shown_path = match &entry.link_target {
        Some(target) => format!(
            "{path} → {}",
            crate::path_utils::plain_path(target).display()
        ),
        None => path.clone(),
    };
    let mut details = column![name].spacing(SP1).width(Length::Fill);
    if let Some(description) = entry.description.as_deref().filter(|d| !d.is_empty()) {
        details = details.push(ui::fill_line(
            look,
            Role::Body,
            Ink::Text2,
            ui::ltr(description),
        ));
    }
    details = details
        .push(ui::fill_line(
            look,
            Role::Body,
            Ink::Text2,
            ui::ltr(&skills_view::meta_line(entry)),
        ))
        .push(
            ui::tc(look, Role::Body, Ink::Text2, ui::ltr(&shown_path))
                .wrapping(Wrapping::WordOrGlyph),
        );
    let actions = row![
        ui::btn(look, Kind::Ghost, "Open")
            .on_press_maybe((!busy).then_some(Msg::OpenSkill(entry.id.clone()))),
        ui::btn(look, Kind::Ghost, "Copy path").on_press(Msg::CopySkillPath(path)),
        ui::btn(look, Kind::Ghost, "Export")
            .on_press_maybe((!busy).then_some(Msg::ExportSkill(entry.id.clone()))),
    ]
    .spacing(SP1);
    ui::flat_card(
        look,
        row![details, actions]
            .spacing(SP4)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .into()
}
