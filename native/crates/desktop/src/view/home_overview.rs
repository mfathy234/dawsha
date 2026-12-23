//! The Brief, Focus timer, Quick actions and Projects cards of Home.

use crate::app::{day_facts, App, HomeCardMsg, Layout, Msg};
use crate::home::{card_state, span_text, CardState};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, icons, BarSize, Ink, Kind, Level, Look, Role};
use dawsha_recap::work_dashboard::active_ms;
use iced::widget::{column, container, mouse_area, responsive, row, Column, Row, Space};
use iced::{Element, Length, Padding};

const PROJECTS_MAX: usize = 8;
/// The width of the bar that stands for a number not read yet.
const PENDING_WIDTH: f32 = 56.0;

fn send(message: HomeCardMsg) -> Msg {
    Msg::HomeCard(message)
}

fn stat(
    look: &Look,
    value: Option<String>,
    label: &'static str,
    ink: Ink,
    note: Option<String>,
    open: Layout,
) -> Element<'static, Msg> {
    let look = *look;
    // A narrow tile puts what follows the number on a line of its own, so neither is cut.
    let face = responsive(move |size| {
        let number = value.clone().unwrap_or_default();
        // A long number steps down a size before it is cut.
        let role = if ui::text_width(&number, Role::PageTitle, None) > size.width {
            Role::CardTitle
        } else {
            Role::PageTitle
        };
        let figure: Element<'static, Msg> = match &value {
            Some(value) => ui::line(&look, role, ink, value.clone()).into(),
            None => ui::skeleton(&look, Length::Fixed(PENDING_WIDTH), 20.0),
        };
        let mut figure = row![figure]
            .spacing(ui::tokens::SP1)
            .align_y(iced::Alignment::Center);
        let mut face = column![].spacing(2).width(Length::Fill);
        let small = |note: &String| ui::line(&look, Role::Caption, Ink::Text3, note.clone());
        // A note with no room beside its number goes under it.
        let narrow = note.as_ref().is_some_and(|note| {
            ui::text_width(&number, role, None)
                + ui::text_width(note, Role::Caption, None)
                + ui::tokens::SP2
                > size.width
        });
        if let Some(note) = note.as_ref().filter(|_| !narrow) {
            figure = figure.push(small(note));
        }
        face = face
            .push(figure)
            .push(ui::tc(&look, Role::Secondary, Ink::Text3, label));
        if let Some(note) = note.as_ref().filter(|_| narrow) {
            face = face.push(small(note));
        }
        container(face)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    });
    let tile = ui::well_card(&look, face, ui::tokens::R_CONTROL)
        .height(Length::Fill)
        .padding([0.0, ui::tokens::SP2]);
    let area = mouse_area(tile)
        .on_press(Msg::SetLayout(open))
        .interaction(iced::mouse::Interaction::Pointer);
    container(
        ui::focus::stop(area)
            .radius(ui::tokens::R_CONTROL)
            .press(move || vec![Msg::SetLayout(open)]),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// The brief says a failed read in its head: its tiles have no room for a sentence.
pub(super) fn brief_tools(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    if app.home.recap_error.is_none() {
        return Vec::new();
    }
    vec![
        ui::line(
            &look,
            Role::Secondary,
            Ink::Danger,
            "Could not read today’s work.",
        )
        .into(),
        ui::btn(&look, Kind::Ghost, "Retry")
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::Reload))
            .into(),
    ]
}

pub(super) fn brief_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let facts = day_facts(app);
    let done = app
        .panes
        .iter()
        .filter(|pane| pane.kind.agent().is_some())
        .filter(|pane| card_state(pane.activity, pane.ended()) == CardState::Done)
        .count();
    let trend = app.home.reports.as_ref().and_then(|reports| {
        let now = now_millis();
        let elapsed = now - crate::home_day::day_start(now);
        let start = reports[0].start;
        let before: i64 = reports[0]
            .items
            .iter()
            .map(|item| active_ms(item, start, (start + elapsed).min(reports[0].end)))
            .sum();
        (before > 0).then(|| {
            let change = (facts.total_ms - before) * 100 / before;
            format!("{}{change}%", if change >= 0 { "+" } else { "" })
        })
    });
    let none = || "—".to_string();
    let pending = app.home.recap.is_none() && app.home.recap_error.is_none();
    let read = |value: String| (!pending).then_some(value);
    let stats: Vec<Element<'static, Msg>> = vec![
        stat(
            &look,
            Some(facts.needs.to_string()),
            "Need you",
            if facts.needs > 0 {
                Ink::Needs
            } else {
                Ink::Text
            },
            None,
            Layout::Inbox,
        ),
        stat(
            &look,
            Some(facts.working.to_string()),
            "Working",
            Ink::Working,
            None,
            Layout::Grid,
        ),
        stat(
            &look,
            Some(done.to_string()),
            "Done, unseen",
            Ink::Done,
            None,
            Layout::Inbox,
        ),
        stat(
            &look,
            read(if facts.total_ms > 0 {
                span_text(facts.total_ms)
            } else {
                none()
            }),
            "Time today",
            Ink::Text,
            trend,
            Layout::Delivery,
        ),
        stat(
            &look,
            read(
                facts
                    .cost_usd
                    .map_or_else(none, |cost| format!("${cost:.2}")),
            ),
            "Spend today",
            Ink::Text,
            None,
            Layout::Usage,
        ),
        stat(
            &look,
            read(if facts.files > 0 {
                (facts.added + facts.removed).to_string()
            } else {
                none()
            }),
            "Lines committed",
            Ink::Text,
            (facts.files > 0).then(|| format!("+{} −{}", facts.added, facts.removed)),
            Layout::Delivery,
        ),
    ];
    container(
        Row::with_children(stats)
            .spacing(ui::tokens::SP2)
            .height(Length::Fill),
    )
    .padding(Padding {
        top: 0.0,
        ..Padding::from(ui::tokens::SP3)
    })
    .height(Length::Fill)
    .into()
}

pub(super) fn focus_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let timer = app.home.focus;
    let left = timer.remaining(now_millis());
    let share = 1.0 - left as f32 / timer.length() as f32;
    let action = if timer.ends_at.is_some() {
        "Pause"
    } else if left < timer.length() {
        "Resume"
    } else {
        "Start"
    };
    let count = if timer.done > 0 {
        format!(
            "{} done this session",
            crate::home_summary::many(timer.done as usize, "focus block")
        )
    } else {
        "Work in 25-minute blocks with 5-minute breaks.".to_string()
    };
    let buttons = row![
        ui::btn(&look, Kind::Primary, action)
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::FocusToggle)),
        ui::btn(&look, Kind::Ghost, "Reset")
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::FocusReset)),
        ui::btn(&look, Kind::Ghost, "Skip")
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::FocusSkip)),
    ]
    .spacing(ui::tokens::SP1);
    column![
        ui::tc(
            &look,
            Role::MetricXl,
            Ink::Text,
            crate::focus_timer::clock(left)
        ),
        ui::tc(
            &look,
            Role::Secondary,
            Ink::Text3,
            if timer.on_break { "Break" } else { "Focus" }
        ),
        ui::bar(&look, Some(share), BarSize::Md, Level::Normal, false),
        buttons,
        ui::tc(&look, Role::Caption, Ink::Text3, count),
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fill)
    .align_x(iced::Alignment::Center)
    .into()
}

pub(super) fn actions_body(p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let action = |label: &'static str, icon, message: Msg| {
        ui::btn(&look, Kind::Default, label)
            .icon(icon)
            .fill()
            .on_press(message)
    };
    column![
        action("New session", icons::PLUS, Msg::ToggleNew),
        action("Resume", icons::TERMINAL, Msg::ToggleResume),
        action("Board", icons::NAV_BRIEF, Msg::SetLayout(Layout::TeamBoard)),
        action("Work", icons::NAV_WORK, Msg::SetLayout(Layout::Delivery)),
        action("Files", icons::FOLDER, Msg::SetLayout(Layout::Files)),
        action(
            "Commands",
            icons::NAV_VIEWS,
            Msg::Commands(crate::app::palette::CommandMsg::Open)
        ),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

pub(super) fn projects_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let folders = app
        .settings
        .recent_folders
        .iter()
        .take(PROJECTS_MAX)
        .collect::<Vec<_>>();
    if folders.is_empty() {
        return ui::empty_line(&look, "Add a project to get started.");
    }
    let name_of = |folder: &str| {
        app.settings
            .project_names
            .get(folder)
            .cloned()
            .unwrap_or_else(|| crate::recent::label(folder))
    };
    let time_of = |name: &str| -> i64 {
        app.home
            .recap
            .iter()
            .flat_map(|recap| &recap.rows)
            .filter(|row| row.project == name)
            .map(|row| row.active_ms)
            .sum()
    };
    let most = folders
        .iter()
        .map(|folder| time_of(&crate::recent::label(folder)))
        .max()
        .unwrap_or(0)
        .max(1);
    let mut list = Column::new().spacing(ui::tokens::SP2);
    for folder in folders {
        let open = app
            .panes
            .iter()
            .enumerate()
            .filter(|(_, pane)| pane.kind.agent().is_some())
            .filter(|(_, pane)| {
                pane.launch
                    .as_ref()
                    .is_some_and(|launch| crate::recent::same(&launch.cwd, folder))
            })
            .collect::<Vec<_>>();
        let needs = open
            .iter()
            .filter(|(_, pane)| card_state(pane.activity, pane.ended()) == CardState::Needs)
            .count();
        let time = time_of(&crate::recent::label(folder));
        let mut meta = vec![if open.is_empty() {
            "Nothing open".to_string()
        } else {
            format!("{} open", open.len())
        }];
        if needs > 0 {
            meta.push(format!("{needs} need you"));
        }
        if time > 0 {
            meta.push(format!("{} today", span_text(time)));
        }
        let press = open.first().map_or_else(
            || send(HomeCardMsg::StartIn(folder.clone())),
            |(index, _)| Msg::HomeOpen(*index),
        );
        let name = name_of(folder);
        let row = ui::list_row(&look, name.clone())
            .lead(ui::Lead::Element(
                super::sidebar::picture(app, folder, ui::tokens::H_SM)
                    .unwrap_or_else(|| ui::avatar(&look, &name)),
            ))
            .secondary(meta.join(" · "))
            .trailing(ui::icon_btn(
                &look,
                icons::PLUS,
                "New session in this project",
                ui::IconSize::Sm,
                false,
                Some(send(HomeCardMsg::StartIn(folder.clone()))),
            ))
            .trailing(
                ui::btn(&look, Kind::Ghost, "Resume")
                    .size(ui::Size::Sm)
                    .on_press(send(HomeCardMsg::ResumeIn(folder.clone()))),
            )
            .on_press(press);
        let mut item = column![row].spacing(2);
        if time > 0 {
            item = item.push(
                container(
                    Row::new()
                        .push(ui::bar(
                            &look,
                            Some(time as f32 / most as f32),
                            BarSize::Sm,
                            Level::Normal,
                            false,
                        ))
                        .push(Space::new().width(Length::Fixed(0.0))),
                )
                .padding([0.0, ui::tokens::SP2]),
            );
        }
        list = list.push(item);
    }
    list.into()
}
