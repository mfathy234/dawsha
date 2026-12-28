//! The Work page: the header with the period, the page tabs with the search and project filter, and the chosen tab.

use super::delivery::delivery_body;
use super::scheduled::scheduled_body;
use super::{work_sessions, work_tickets};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle};
use crate::work_ui::{WorkMode, WorkMsg as Wm, READING, SEARCH_ID};
use dawsha_recap::work_dashboard::WorkPeriod;
use dawsha_recap::work_search::{work_project_options, ProjectOption};
use dawsha_recap::work_tickets::work_tickets;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row, stack, Space};
use iced::{Element, Length, Padding};

/// The widest the page's content grows.
const WIDEST: f32 = 1280.0;
const SEARCH_WIDTH: f32 = 240.0;
const SEARCH_NARROWEST: f32 = 120.0;
const SELECT_WIDTH: f32 = 200.0;
const STEP_LABEL: f32 = 120.0;

pub(super) fn act(message: Wm) -> Msg {
    Msg::Work(message)
}

/// The room the periods, the stepper and the two buttons take side by side.
fn actions_width(period_name: &str) -> f32 {
    let word = |text: &str, pad: f32| ui::text_width(text, Role::Label, None) + pad;
    let periods: f32 = ["Today", "This week", "This month"]
        .iter()
        .map(|text| word(text, 28.0))
        .sum::<f32>()
        + 10.0;
    let step = 2.0 * ui::tokens::H_LG + STEP_LABEL.max(word(period_name, 0.0)) + 8.0;
    periods + step + word("Copy summary", 28.0) + word("Refresh", 28.0) + 3.0 * ui::tokens::SP2
}

fn header_actions(app: &App, look: &Look, width: f32) -> Element<'static, Msg> {
    let work = &app.work;
    let periods = [
        ("Today", WorkPeriod::Today),
        ("This week", WorkPeriod::Week),
        ("This month", WorkPeriod::Month),
    ]
    .into_iter()
    .map(|(label, period)| ui::segment(label, work.period == period, act(Wm::Period(period))))
    .collect();
    let (previous, next) = match work.period {
        WorkPeriod::Today => ("Previous day", "Next day"),
        WorkPeriod::Week => ("Previous week", "Next week"),
        WorkPeriod::Month => ("Previous month", "Next month"),
    };
    let back = (!work.loading || work.read.is_some()).then(|| act(Wm::Step(-1)));
    let forward = (work.offset != 0).then(|| act(Wm::Step(1)));
    let stepper = row![
        ui::icon_btn(
            look,
            ui::icons::CHEVRON_LEFT,
            previous,
            ui::IconSize::Md,
            false,
            back,
        ),
        container(ui::line(look, Role::Label, Ink::Text, work.period_name()))
            .width(Length::Fixed(STEP_LABEL.max(ui::text_width(
                &work.period_name(),
                Role::Label,
                None
            ))))
            .align_x(Horizontal::Center),
        ui::icon_btn(
            look,
            ui::icons::CHEVRON_RIGHT,
            next,
            ui::IconSize::Md,
            false,
            forward,
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Vertical::Center);
    let copy = (!work.loading && work.read.is_some()).then(|| act(Wm::CopySummary));
    let period = row![ui::segmented(look, SegStyle::Soft, false, periods), stepper,]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    let buttons = row![
        ui::btn(look, Kind::Ghost, "Copy summary").on_press_maybe(copy),
        ui::btn(look, Kind::Ghost, "Refresh")
            .on_press_maybe((!work.loading).then(|| act(Wm::Refresh))),
    ]
    .spacing(ui::tokens::SP2);
    if width < actions_width(&work.period_name()) {
        return column![period, buttons].spacing(ui::tokens::SP2).into();
    }
    row![period, buttons]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)
        .into()
}

/// Title and subtitle at the start, the period controls at the end; on a narrow page they take a line of their own.
fn header<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        let subtitle = format!("What got done · {}", app.work.period_name());
        let words = ui::text_width(&subtitle, Role::Secondary, None);
        let need = words + actions_width(&app.work.period_name()) + 3.0 * ui::tokens::SP6;
        if need <= size.width {
            return ui::page_header(
                &look,
                "Work",
                Some(subtitle),
                vec![header_actions(app, &look, f32::INFINITY)],
            );
        }
        column![
            container(
                column![
                    column![
                        ui::tc(&look, Role::PageTitle, Ink::Text, "Work"),
                        ui::tc(&look, Role::Secondary, Ink::Text3, subtitle),
                    ],
                    header_actions(app, &look, size.width - 2.0 * ui::tokens::SP6),
                ]
                .spacing(ui::tokens::SP3)
            )
            .padding(Padding::from([ui::tokens::SP4, ui::tokens::SP6]))
            .width(Length::Fill),
            ui::seam(&look),
        ]
        .into()
    })
    .height(Length::Shrink)
    .into()
}

pub(super) fn tabs(app: &App, look: &Look) -> Element<'static, Msg> {
    let items = [
        ("Sessions", WorkMode::Sessions),
        ("Tickets", WorkMode::Tickets),
        ("Pull requests", WorkMode::Pulls),
        ("Scheduled", WorkMode::Scheduled),
        ("Releases", WorkMode::Releases),
    ]
    .into_iter()
    .map(|(label, mode)| ui::segment(label, app.work.mode == mode, act(Wm::Mode(mode))))
    .collect();
    ui::segmented(look, SegStyle::Soft, false, items)
}

/// The width of the tabs as [`tabs`] draws them.
pub(super) fn tabs_width() -> f32 {
    [
        "Sessions",
        "Tickets",
        "Pull requests",
        "Scheduled",
        "Releases",
    ]
    .iter()
    .map(|text| ui::text_width(text, Role::Label, None) + 28.0)
    .sum::<f32>()
        + 10.0
}

/// The projects with rows in the period, on the shown tab; a chosen one stays even without any.
fn project_choices(app: &App) -> (usize, Vec<ProjectOption>) {
    let work = &app.work;
    let now = crate::services::now_millis();
    let (rows, mut options) = match (work.read.as_ref(), work.window(now)) {
        (Some(read), Some((start, end))) if work.mode == WorkMode::Tickets => {
            let tickets = work_tickets(&read.report.items, start, end);
            let options = work_project_options(
                tickets
                    .iter()
                    .map(|t| (t.project_id.as_str(), t.project.as_str())),
            );
            (tickets.len(), options)
        }
        (Some(read), _) => {
            let options = work_project_options(
                read.report
                    .items
                    .iter()
                    .map(|i| (i.project_id.as_str(), i.project.as_str())),
            );
            (read.report.items.len(), options)
        }
        _ => (0, Vec::new()),
    };
    if let Some(id) = work.project.as_ref() {
        if !options.iter().any(|option| &option.project_id == id) {
            options.push(ProjectOption {
                project_id: id.clone(),
                project: work.project_label.clone(),
                count: 0,
            });
        }
    }
    (rows, options)
}

fn search(app: &App, look: &Look, width: f32) -> Element<'static, Msg> {
    let text = app.work.search.clone();
    let field: Element<'static, Msg> = ui::field(look, "Search work…", text.clone())
        .search()
        .height(30.0)
        .id(iced::widget::Id::new(SEARCH_ID))
        .on_input(|text| act(Wm::Search(text)))
        .into();
    if text.is_empty() {
        return container(field).width(Length::Fixed(width)).into();
    }
    let clear = container(ui::icon_btn(
        look,
        ui::icons::CLOSE_SMALL,
        "Clear search",
        ui::IconSize::Sm,
        false,
        Some(act(Wm::ClearSearch)),
    ))
    .width(Length::Fill)
    .height(Length::Fixed(30.0))
    .align_x(Horizontal::Right)
    .align_y(Vertical::Center)
    .padding(Padding::ZERO.right(ui::tokens::SP1));
    container(stack![field, clear])
        .width(Length::Fixed(width))
        .into()
}

fn filters(app: &App, look: &Look, search_width: f32) -> Element<'static, Msg> {
    let (rows, options) = project_choices(app);
    let mut choices = vec![ui::Choice::new("", format!("All projects ({rows})"))];
    choices.extend(options.into_iter().map(|option| {
        let count = format!(" ({})", option.count);
        let room = SELECT_WIDTH - 44.0 - ui::text_width(&count, Role::Body, None);
        let name = ui::fit_width(&option.project, room, Role::Body, None);
        ui::Choice::new(option.project_id, format!("{name}{count}"))
    }));
    let clears = !app.work.search.is_empty() && app.work.edit.is_none() && !app.dialog_open();
    let line = row![
        search(app, look, search_width),
        ui::select_field(
            look,
            choices,
            app.work.project.as_deref().unwrap_or(""),
            SELECT_WIDTH,
            |id| act(Wm::Project((!id.is_empty()).then_some(id))),
        ),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    ui::watch::escape_in_order(line, clears.then(|| act(Wm::ClearSearch)))
}

/// The page tabs at the start and the filters at the end, on one line while both fit.
fn toolbar<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    if matches!(app.work.mode, WorkMode::Pulls | WorkMode::Scheduled) {
        return row![tabs(app, &look)].into();
    }
    responsive(move |size| {
        let beside = size.width - tabs_width() - SELECT_WIDTH - 2.0 * ui::tokens::SP3;
        if beside >= SEARCH_NARROWEST {
            row![
                tabs(app, &look),
                Space::new().width(Length::Fill),
                filters(app, &look, beside.min(SEARCH_WIDTH)),
            ]
            .spacing(ui::tokens::SP3)
            .align_y(Vertical::Center)
            .into()
        } else {
            let room = size.width - SELECT_WIDTH - ui::tokens::SP3;
            column![
                tabs(app, &look),
                filters(app, &look, room.clamp(SEARCH_NARROWEST, SEARCH_WIDTH)),
            ]
            .spacing(ui::tokens::SP2)
            .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

fn chosen_project(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    app.work.project.as_ref()?;
    Some(
        row![
            ui::line(
                look,
                Role::Secondary,
                Ink::Text2,
                ui::fit_width(&app.work.project_label, 320.0, Role::Secondary, None),
            ),
            ui::icon_btn(
                look,
                ui::icons::CLOSE_SMALL,
                "Remove project filter",
                ui::IconSize::Sm,
                false,
                Some(act(Wm::Project(None))),
            ),
        ]
        .spacing(ui::tokens::SP1)
        .align_y(Vertical::Center)
        .into(),
    )
}

/// Whether today is on screen, was read and holds nothing.
fn empty_day(app: &App) -> bool {
    let work = &app.work;
    work.period == WorkPeriod::Today
        && work.offset == 0
        && work
            .read
            .as_ref()
            .is_some_and(|read| read.report.items.is_empty())
        && work
            .recap
            .as_ref()
            .is_none_or(|recap| recap.rows.is_empty())
}

/// The room the empty page takes under the filters.
const EMPTY_HEIGHT: f32 = 380.0;

/// The page of a tab with nothing in it: what will be listed, and a way to it.
pub(super) fn nothing_here<'a>(
    app: &App,
    look: &Look,
    title: &'static str,
    sentence: String,
) -> Element<'a, Msg> {
    let searched = !app.work.search.trim().is_empty();
    let way = |kind, words, message| -> Element<'a, Msg> {
        ui::btn(look, kind, words).on_press(message).into()
    };
    let (icon, actions) = if searched {
        let clear = way(Kind::Default, "Clear search", act(Wm::ClearSearch));
        (ui::icons::SEARCH, vec![clear])
    } else if app.work.project.is_some() {
        let all = way(Kind::Default, "All projects", act(Wm::Project(None)));
        (ui::icons::HISTORY, vec![all])
    } else {
        let mut actions = vec![way(Kind::Default, "New session", Msg::ToggleNew)];
        if app.work.period == WorkPeriod::Today {
            let week = act(Wm::Period(WorkPeriod::Week));
            actions.push(way(Kind::Ghost, "Show this week", week));
        }
        (ui::icons::HISTORY, actions)
    };
    container(ui::empty_page(look, icon, title, sentence, actions))
        .height(Length::Fixed(EMPTY_HEIGHT))
        .into()
}

fn report_page<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    // An empty day is told once, by the page itself.
    let mut page = column![]
        .push((!empty_day(app)).then(|| work_sessions::today(app, look)))
        .push(toolbar(app, look))
        .spacing(ui::tokens::SP4);
    if let Some(chip) = chosen_project(app, look) {
        page = page.push(chip);
    }
    if let Some(error) = app.work.error {
        page = page.push(ui::callout(look, ui::Severity::Error, error, None));
    }
    let parts = match app.work.read.as_ref() {
        None => {
            if app.work.loading {
                page = page.push(ui::empty_line(look, READING));
            }
            Vec::new()
        }
        Some(read) if app.work.mode == WorkMode::Tickets => {
            work_tickets::parts(app, look, &read.report)
        }
        Some(read) => work_sessions::parts(app, look, &read.report),
    };
    for part in parts {
        page = page.push(part);
    }
    page.into()
}

/// The Work page. A pull request's review and the pull request tool take the whole page, as before.
pub(super) fn work_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    if app.work.mode == WorkMode::Releases {
        return super::work_releases::releases_view(app, &look);
    }
    let body = if app.work.mode == WorkMode::Pulls {
        column![toolbar(app, &look), delivery_body(&app.delivery, &look)]
            .spacing(ui::tokens::SP4)
            .into()
    } else if app.work.mode == WorkMode::Scheduled {
        column![toolbar(app, &look), scheduled_body(app, &look)]
            .spacing(ui::tokens::SP4)
            .into()
    } else {
        report_page(app, &look)
    };
    column![
        header(app, &look),
        ui::page(&look, container(body).max_width(WIDEST)),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// The note that says whether the copy worked.
pub(super) fn toast(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let (done, _) = app.work.copied?;
    let look = Look::new(p);
    let (severity, words) = if done {
        (ui::Severity::Info, "Copied")
    } else {
        (
            ui::Severity::Error,
            "Could not copy the summary. Try again.",
        )
    };
    Some(ui::toast(
        &look,
        severity,
        words,
        Vec::new(),
        act(Wm::DismissCopied),
    ))
}
