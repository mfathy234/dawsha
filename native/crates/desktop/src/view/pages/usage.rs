//! The Usage page: the range, the four tiles, the chart and the export dialog. The limits and tables are beside it.

use super::{cost_lists, cost_over, usage_tables};
use crate::app::pages::{CostMsg, CostTab, PageMsg, UsageMsg, UsageState, AMOUNT_ID};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP5, SP7, SP8};
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle, Tone};
use crate::usage_page::{self, Metric, Reports, Tile};
use dawsha_usage::agent::Agent as UsageAgent;
use dawsha_usage::csv::{ExportGrouping, ExportRange};
use dawsha_usage::window::UsageRange;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

/// Under this content width the overview's tiles go two to a row and the tables stack.
pub(super) const NARROW: f32 = 900.0;
const PLOT: f32 = 150.0;
const AXIS: f32 = 44.0;
const TILE: f32 = 98.0;
/// The room a tile's note takes when it needs a second line.
const NOTE_LINE: f32 = 16.0;
/// Under this content width the legend goes under the chart's title.
const LEGEND_UNDER: f32 = 640.0;

fn send(message: UsageMsg) -> Msg {
    Msg::Page(PageMsg::Usage(message))
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.pages.usage;
    let width = app.grid_area().w - 2.0 * SP7;
    let mut body = column![].spacing(SP4);
    if let Some(error) = &state.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if let Some(name) = state.saved.as_ref().and_then(|path| path.file_name()) {
        body = body.push(
            row![
                ui::t(
                    &look,
                    Role::Secondary,
                    ui::ltr(&format!("Saved {}.", name.to_string_lossy()))
                ),
                ui::btn(&look, Kind::Ghost, "Show in folder").on_press(send(UsageMsg::Reveal)),
            ]
            .spacing(SP3)
            .align_y(Vertical::Center),
        );
    }
    match &state.reports {
        None if state.loading => {
            body = body.push(ui::loading(&look, "Reading your agents' history..."))
        }
        None => {}
        Some(reports) => {
            body = body.push(match state.cost.tab {
                CostTab::Overview => cost_over::overview(app, &look, &reports.cost, width),
                CostTab::Sessions => cost_lists::sessions(app, &look, &reports.cost),
                CostTab::Releases => cost_lists::releases(app, &look, width),
            });
            if state.cost.tab == CostTab::Overview {
                body = body.push(more(app, &look, reports, width));
            }
        }
    }
    let body = container(body).width(Length::Fill).padding(Padding {
        top: 0.0,
        right: SP7,
        bottom: SP8,
        left: SP7,
    });
    ui::scroll(&look, column![head(state, &look, width), body])
}

/// What the page also shows, under the overview: sessions and the busiest time, the chart by tokens or cost, the limits
/// and the two tables.
fn more(app: &App, look: &Look, reports: &Reports, width: f32) -> Element<'static, Msg> {
    let shown = usage_page::shown_agents(&reports.shown);
    column![
        tiles(look, reports, width),
        chart(app, look, reports, &shown, width < LEGEND_UNDER),
        usage_tables::limits(app, look, &reports.shown),
        usage_tables::tables(app, look, &reports.shown, &shown, width < NARROW),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            usage_page::notes(&reports.shown, &shown),
        ),
    ]
    .spacing(SP4)
    .into()
}

/// The title, the three views, the range and the export.
fn head(state: &UsageState, look: &Look, width: f32) -> Element<'static, Msg> {
    let views = [
        (CostTab::Overview, "Overview"),
        (CostTab::Sessions, "Sessions"),
        (CostTab::Releases, "Releases"),
    ]
    .into_iter()
    .map(|(tab, label)| {
        ui::tab(
            label,
            state.cost.tab == tab,
            send(UsageMsg::Cost(CostMsg::Tab(tab))),
        )
    })
    .collect();
    let ranges = [
        (UsageRange::Today, "Today"),
        (UsageRange::Days7, "7 days"),
        (UsageRange::Days30, "30 days"),
    ]
    .into_iter()
    .map(|(range, label)| ui::tab(label, state.range == range, send(UsageMsg::Range(range))))
    .collect();
    let left = row![
        ui::tc(look, Role::PageTitle, Ink::Text, "Usage"),
        ui::tabs(look, false, views),
    ]
    .spacing(SP4)
    .align_y(Vertical::Center);
    let right = row![
        ui::tabs(look, false, ranges),
        ui::btn(look, Kind::Default, "Export CSV")
            .on_press_maybe((!state.exporting).then_some(send(UsageMsg::AskExport))),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    let head: Element<'static, Msg> = if width < NARROW {
        column![left, right].spacing(SP3).into()
    } else {
        row![left, Space::new().width(Length::Fill), right]
            .align_y(Vertical::Center)
            .into()
    };
    container(head)
        .width(Length::Fill)
        .padding(Padding::from([SP5, SP7]))
        .into()
}

fn tile(look: &Look, tile: Tile, height: f32) -> Element<'static, Msg> {
    let mut words = column![
        ui::tc(look, Role::Secondary, Ink::Text2, tile.label),
        ui::line(look, Role::Display, Ink::Text, tile.value),
    ]
    .spacing(2);
    if let Some(note) = tile.note {
        words = words.push(ui::tc(look, Role::Secondary, Ink::Text2, note));
    }
    ui::card(look, words)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

fn tiles(look: &Look, reports: &Reports, width: f32) -> Element<'static, Msg> {
    let [_, _, sessions, busiest] = usage_page::tiles(reports);
    let found = [sessions, busiest];
    let per_row = 2;
    let inside = (width - (per_row - 1) as f32 * SP4) / per_row as f32 - 2.0 * SP4;
    let wraps = found
        .iter()
        .filter_map(|tile| tile.note.as_ref())
        .any(|note| ui::text_width(note, Role::Secondary, None) > inside);
    let height = if wraps { TILE + NOTE_LINE } else { TILE };
    let mut all = found.into_iter().map(|found| tile(look, found, height));
    let mut rows = column![].spacing(SP4);
    loop {
        let next: Vec<_> = all.by_ref().take(per_row).collect();
        if next.is_empty() {
            return rows.into();
        }
        rows = rows.push(iced::widget::Row::with_children(next).spacing(SP4));
    }
}

fn chart(
    app: &App,
    look: &Look,
    reports: &Reports,
    shown: &[UsageAgent],
    narrow: bool,
) -> Element<'static, Msg> {
    let report = &reports.shown;
    let metric = app.pages.usage.metric;
    let what = if metric == Metric::Tokens {
        "Tokens"
    } else {
        "Cost"
    };
    let per = if report.hourly { "hour" } else { "day" };
    let pick = ui::segmented(
        look,
        SegStyle::Accent,
        false,
        [(Metric::Tokens, "Tokens"), (Metric::Cost, "Cost")]
            .into_iter()
            .map(|(value, label)| ui::segment(label, metric == value, send(UsageMsg::Chart(value))))
            .collect(),
    );
    let title = row![
        ui::line(
            look,
            Role::CardTitle,
            Ink::Text,
            format!("{what} per {per}")
        ),
        pick,
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    let mut legend = row![].spacing(SP3).align_y(Vertical::Center);
    let used = |agent: &&UsageAgent| {
        report
            .by_agent
            .iter()
            .any(|row| row.agent == **agent && (row.tokens > 0.0 || row.cost_usd.is_some()))
    };
    for agent in shown.iter().filter(used) {
        legend = legend.push(
            ui::chip(look, Tone::Neutral, agent.label()).dot_of(ui::agent_color(
                look,
                app.settings.theme,
                *agent,
            )),
        );
    }
    let head: Element<'static, Msg> = if narrow {
        column![title, legend.wrap()].spacing(SP3).into()
    } else {
        row![title, Space::new().width(Length::Fill), legend]
            .spacing(SP3)
            .align_y(Vertical::Center)
            .into()
    };
    let empty = match metric {
        Metric::Cost if !report.has_cost => Some("No use with a known price in this range."),
        Metric::Tokens if !report.has_tokens => Some("No usage found in this range."),
        _ => None,
    };
    let plot: Element<'static, Msg> = match empty {
        Some(line) => ui::empty_line(look, line),
        None => plot(app, look, reports, shown, metric),
    };
    ui::card(look, column![head, plot].spacing(SP3))
        .width(Length::Fill)
        .into()
}

fn plot(
    app: &App,
    look: &Look,
    reports: &Reports,
    shown: &[UsageAgent],
    metric: Metric,
) -> Element<'static, Msg> {
    let bars = usage_page::bars(&reports.shown, shown, metric);
    let top = bars
        .iter()
        .map(|bar| bar.parts.iter().map(|(_, value)| value).sum::<f64>())
        .fold(0.0, f64::max);
    let stacks = bars
        .into_iter()
        .map(|bar| ui::Stack {
            label: bar.label,
            tip: bar.tip,
            parts: bar
                .parts
                .into_iter()
                .map(|(agent, value)| (value, ui::agent_color(look, app.settings.theme, agent)))
                .collect(),
        })
        .collect();
    let mark = |value: f64| {
        container(ui::line(
            look,
            Role::MonoSm,
            Ink::Text3,
            usage_page::amount_text(value, metric),
        ))
        .width(Length::Fill)
        .align_x(Horizontal::Right)
    };
    let gap = || Space::new().height(Length::Fill);
    let axis = column![mark(top), gap(), mark(top / 2.0), gap(), mark(0.0)]
        .width(Length::Fixed(AXIS))
        .height(Length::Fixed(PLOT));
    let drawn = row![axis, ui::stacked(look, stacks, top, PLOT)].spacing(SP2);
    ui::tile(look, ui::Tile::Well, column![drawn].spacing(SP1))
        .width(Length::Fill)
        .into()
}

/// The dialog that asks what to export before the save dialog opens.
pub(super) fn export_dialog(state: &UsageState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let ranges = [
        ExportRange::Today,
        ExportRange::Week,
        ExportRange::Month,
        ExportRange::LastMonth,
        ExportRange::All,
    ];
    let range_choices = ranges
        .iter()
        .map(|range| ui::Choice::new(range.label(), range.label()))
        .collect();
    let groupings = [
        (ExportGrouping::DayProjectAgent, "Day, project and agent"),
        (ExportGrouping::Day, "Day"),
        (ExportGrouping::Project, "Project"),
        (ExportGrouping::Session, "Session"),
    ];
    let grouping_choices = groupings
        .iter()
        .map(|(_, label)| ui::Choice::new(*label, *label))
        .collect();
    let chosen_grouping = groupings
        .iter()
        .find(|(grouping, _)| *grouping == state.export_grouping)
        .map_or("", |(_, label)| label);
    let field = |label: &'static str, picker: Element<'static, Msg>| {
        column![ui::tc(&look, Role::Secondary, Ink::Text2, label), picker].spacing(SP1)
    };
    let body =
        column![
        field(
            "Range",
            ui::select_field(
                &look,
                range_choices,
                state.export_range.label(),
                360.0,
                move |picked| send(UsageMsg::ExportRange(
                    ranges
                        .into_iter()
                        .find(|range| range.label() == picked)
                        .unwrap_or(ExportRange::Month)
                )),
            )
        ),
        field(
            "One row per",
            ui::select_field(&look, grouping_choices, chosen_grouping, 360.0, move |picked| {
                send(UsageMsg::ExportGrouping(
                    groupings
                        .into_iter()
                        .find(|(_, label)| *label == picked)
                        .map_or(ExportGrouping::DayProjectAgent, |(grouping, _)| grouping),
                ))
            })
        ),
        ui::tc(
            &look,
            Role::Secondary,
            Ink::Text2,
            "Columns: date, project, agent, model, input, output, cache read, cache write, cost.",
        ),
    ]
        .spacing(SP3);
    ui::dialog_layer(
        &look,
        ui::dialog_frame(
            &look,
            "Export usage",
            body.into(),
            vec![
                ui::btn(&look, Kind::Ghost, "Cancel")
                    .on_press(send(UsageMsg::CancelExport))
                    .into(),
                ui::btn(&look, Kind::Primary, "Save CSV…")
                    .on_press_maybe((!state.exporting).then_some(send(UsageMsg::Save)))
                    .into(),
            ],
        ),
    )
}

/// The dialog that takes the amount a project may pass in a week.
pub(super) fn amount_dialog<'a>(typed: &str, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let valid = crate::app::project_care::parse_amount(typed).is_some();
    let save = send(UsageMsg::Cost(CostMsg::SaveAmount));
    let field = ui::field(&look, "50", typed)
        .on_input(|typed| send(UsageMsg::Cost(CostMsg::Amount(typed))))
        .on_submit(save.clone())
        .label("Dollars in a week, at API prices")
        .id(AMOUNT_ID.into());
    ui::dialog_layer(
        &look,
        ui::dialog_frame(
            &look,
            "Tell me early",
            field.into(),
            vec![
                ui::btn(&look, Kind::Ghost, "Cancel")
                    .on_press(send(UsageMsg::CancelExport))
                    .into(),
                ui::btn(&look, Kind::Primary, "Save")
                    .on_press_maybe(valid.then_some(save))
                    .into(),
            ],
        ),
    )
}
