//! The Usage page's overview: four numbers, the cost of each day, a day by project and "Tell me early".

use crate::app::pages::{CostMsg, PageMsg, UsageMsg};
use crate::app::{App, Msg};
use crate::cost_page::{day_and_time, early_words, CostData};
use crate::format::{cost_text, format_tokens, NOT_REPORTED};
use crate::missions_ui::quota;
use crate::services::now_millis;
use crate::tell_early::{outlook, Outlook};
use crate::ui::tokens::{R_MICRO, R_TAB, SP1, SP2, SP3, SP4};
use crate::ui::{self, BarSize, Ink, Level, Look, Role};
use dawsha_usage::ledger::Bucket;
use dawsha_usage::time::key_date;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

const PLOT: f32 = 200.0;
const BAR: f32 = 24.0;
const TILE: f32 = 116.0;
/// The most projects a day lists.
const PROJECTS_MAX: usize = 8;

fn send(message: CostMsg) -> Msg {
    Msg::Page(PageMsg::Usage(UsageMsg::Cost(message)))
}

struct Figure {
    label: &'static str,
    value: String,
    ink: Ink,
    note: String,
}

fn week_figure(app: &App, provider: &str, label: &'static str) -> Figure {
    let store = quota::snapshot(&app.missions.readings);
    let found = store.get(provider).and_then(|entry| {
        let window = entry.windows.iter().find(|w| w.key == "seven_day")?;
        outlook(&window.key, window.percent, window.resets_at, now_millis())
    });
    let (value, ink, note) = match found {
        Some(Outlook::RunsOut { at, early }) => (
            day_and_time(at),
            Ink::Needs,
            format!("Runs out at this pace, {}", early_words(early)),
        ),
        Some(Outlook::Lasts { percent }) => (
            "Enough".to_string(),
            Ink::Text,
            format!("About {percent:.0}% used when it resets"),
        ),
        None => (
            NOT_REPORTED.to_string(),
            Ink::Text,
            "No weekly reading to go by yet".to_string(),
        ),
    };
    Figure {
        label,
        value,
        ink,
        note,
    }
}

fn figures(app: &App, data: &CostData) -> [Figure; 4] {
    let total = data.range.total;
    let all = total.tokens + total.cache_read;
    let cached = if all > 0.0 {
        total.cache_read / all * 100.0
    } else {
        0.0
    };
    let note = if total.unpriced > 0.0 {
        format!(
            "Not a bill. Leaves out {} tokens with no price.",
            format_tokens(total.unpriced)
        )
    } else {
        "Not a bill. You pay for plans.".to_string()
    };
    [
        Figure {
            label: "At API prices",
            value: cost_text(total.cost()),
            ink: Ink::Text,
            note,
        },
        Figure {
            label: "Tokens",
            value: format_tokens(all),
            ink: Ink::Text,
            note: format!("{cached:.0}% read from the cache"),
        },
        week_figure(app, quota::CODEX, "Codex week"),
        week_figure(app, quota::CLAUDE, "Claude week"),
    ]
}

fn figure_rows(app: &App, look: &Look, data: &CostData, width: f32) -> Element<'static, Msg> {
    let per_row = if width < super::usage::NARROW { 2 } else { 4 };
    let inside = (width - (per_row - 1) as f32 * SP4) / per_row as f32 - 2.0 * SP4;
    let found = figures(app, data);
    let wraps = found
        .iter()
        .any(|figure| ui::text_width(&figure.note, Role::Secondary, None) > inside);
    let height = if wraps { TILE + 16.0 } else { TILE };
    let mut all = found.into_iter().map(|figure| {
        let words = column![
            ui::tc(look, Role::Secondary, Ink::Text2, figure.label),
            ui::line(look, Role::Display, figure.ink, figure.value),
            ui::tc(look, Role::Secondary, Ink::Text2, figure.note),
        ]
        .spacing(SP2);
        Element::from(
            ui::card(look, words)
                .width(Length::Fill)
                .height(Length::Fixed(height)),
        )
    });
    let mut rows = column![].spacing(SP4);
    loop {
        let next: Vec<_> = all.by_ref().take(per_row).collect();
        if next.is_empty() {
            return rows.into();
        }
        rows = rows.push(Row::with_children(next).spacing(SP4));
    }
}

/// What a bar is called: under it when there is room, and in the title of the day.
fn bucket_name(key: &str, hourly: bool, count: usize) -> String {
    if hourly {
        return format!("{}:00", key.get(11..).unwrap_or(key));
    }
    let format = if count <= 7 { "%a" } else { "%a %-d" };
    key_date(key).map_or_else(|| key.to_string(), |date| date.format(format).to_string())
}

fn axis_word(key: &str, at: usize, hourly: bool, count: usize) -> String {
    if hourly {
        let hour = key.get(11..).unwrap_or(key);
        return if at % 3 == 0 {
            hour.to_string()
        } else {
            String::new()
        };
    }
    if count <= 7 {
        return bucket_name(key, false, count);
    }
    match key_date(key) {
        Some(date) if at % 5 == 0 || at + 1 == count => date.format("%-d").to_string(),
        _ => String::new(),
    }
}

fn bucket_usd(bucket: &Bucket) -> f64 {
    bucket.agents.claude.usd + bucket.agents.codex.usd
}

/// The pressed bar, else the latest one with any use.
fn chosen(app: &App, data: &CostData) -> usize {
    let buckets = &data.range.buckets;
    let pressed = app.pages.usage.cost.day.as_ref();
    pressed
        .and_then(|key| buckets.iter().position(|bucket| bucket.key == *key))
        .or_else(|| {
            buckets
                .iter()
                .rposition(|bucket| !bucket.projects.is_empty())
        })
        .unwrap_or(buckets.len().saturating_sub(1))
}

fn block<'a>(height: f32, color: Color) -> Element<'a, Msg> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: R_MICRO.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn bar<'a>(look: &Look, bucket: &Bucket, top: f64, on: bool, word: String) -> Element<'a, Msg> {
    let tall = |usd: f64| {
        if top > 0.0 && usd > 0.0 {
            ((usd / top) as f32 * PLOT).max(2.0)
        } else {
            0.0
        }
    };
    let shade = |color: Color| Color {
        a: if on { 1.0 } else { 0.55 },
        ..color
    };
    let mut stack = Column::new().spacing(2).width(Length::Fixed(BAR));
    for (usd, color) in [
        (bucket.agents.codex.usd, look.p.working),
        (bucket.agents.claude.usd, look.p.accent),
    ] {
        if usd > 0.0 {
            stack = stack.push(block(tall(usd), shade(color)));
        }
    }
    let value = if on {
        cost_text(Some(bucket_usd(bucket)))
    } else {
        String::new()
    };
    let ink = if on { Ink::Text } else { Ink::Text2 };
    let inside = column![
        Space::new().height(Length::Fill),
        ui::line(look, Role::MonoSm, Ink::Text, value),
        stack,
        ui::line(look, Role::Secondary, ink, word),
    ]
    .spacing(SP2)
    .align_x(Horizontal::Center)
    .width(Length::Fill)
    .height(Length::Fill);
    ui::press::press(inside)
        .on_press(send(CostMsg::Day(bucket.key.clone())))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(0.0)
        .ring(R_TAB)
        .into()
}

fn key_of<'a>(look: &Look, color: Color, name: &'static str) -> Element<'a, Msg> {
    row![
        ui::swatch(color, 8.0, 8.0, 4.0),
        ui::line(look, Role::Secondary, Ink::Text2, name)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

fn per_day(app: &App, look: &Look, data: &CostData) -> Element<'static, Msg> {
    let range = &data.range;
    let top = range.buckets.iter().map(bucket_usd).fold(0.0, f64::max);
    let on = chosen(app, data);
    let count = range.buckets.len();
    let gap = if count > 7 { 2.0 } else { SP2 };
    let bars = range.buckets.iter().enumerate().map(|(at, bucket)| {
        let word = axis_word(&bucket.key, at, range.hourly, count);
        bar(look, bucket, top, at == on, word)
    });
    let per = if range.hourly { "hour" } else { "day" };
    let head = row![
        ui::line(look, Role::CardTitle, Ink::Text, format!("Cost per {per}")),
        Space::new().width(Length::Fill),
        key_of(look, look.p.accent, "Claude"),
        key_of(look, look.p.working, "Codex"),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    let plot = Row::with_children(bars)
        .spacing(gap)
        .height(Length::Fixed(PLOT + 64.0));
    ui::card(look, column![head, plot].spacing(SP3))
        .width(Length::Fill)
        .into()
}

fn by_project(app: &App, look: &Look, data: &CostData) -> Element<'static, Msg> {
    let range = &data.range;
    let Some(bucket) = range.buckets.get(chosen(app, data)) else {
        return Space::new().into();
    };
    let name = bucket_name(&bucket.key, range.hourly, range.buckets.len());
    let known = crate::app::sidebar::projects(app);
    let mut found: Vec<_> = bucket.projects.iter().collect();
    found.sort_by(|a, b| b.1.usd.total_cmp(&a.1.usd));
    let total: f64 = found.iter().map(|(_, amount)| amount.usd).sum();
    let head = row![
        container(ui::line(
            look,
            Role::CardTitle,
            Ink::Text,
            format!("{name} by project")
        ))
        .width(Length::Fill),
        ui::line(look, Role::MonoSm, Ink::Text, cost_text(Some(total))),
    ];
    let more = found.len().saturating_sub(PROJECTS_MAX);
    let mut rows = column![head].spacing(SP3);
    for (id, amount) in found.into_iter().take(PROJECTS_MAX) {
        let project = id
            .as_ref()
            .and_then(|id| known.iter().find(|project| project.id == *id));
        let face: Element<'static, Msg> = match project {
            Some(project) => {
                let face = crate::view::sidebar::face_of(app, project);
                ui::project_face(look, &face, 20.0, 1.0)
            }
            None => Space::new().width(20.0).into(),
        };
        let words = project.map_or("Other", |project| project.name.as_str());
        let share = if total > 0.0 {
            (amount.usd / total) as f32
        } else {
            0.0
        };
        rows = rows.push(
            row![
                face,
                container(ui::fill_line(look, Role::Body, Ink::Text, ui::ltr(words)))
                    .width(Length::Fixed(120.0)),
                ui::bar(look, Some(share), BarSize::Sm, Level::Normal, false),
                container(ui::line(
                    look,
                    Role::MonoSm,
                    Ink::Text,
                    cost_text(amount.cost())
                ))
                .width(Length::Fixed(72.0))
                .align_x(Horizontal::Right),
            ]
            .spacing(SP3)
            .align_y(Vertical::Center),
        );
    }
    if more > 0 {
        rows = rows.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("And {more} more."),
        ));
    }
    if bucket.projects.is_empty() {
        rows = rows.push(ui::empty_line(look, "Nothing was used then."));
    }
    ui::card(look, rows).width(Length::Fill).into()
}

fn tell_me(app: &App, look: &Look) -> Element<'static, Msg> {
    let tell = &app.settings.tell_early;
    let amount = tell.amount_usd.map_or_else(
        || "an amount".to_string(),
        crate::app::project_care::dollars,
    );
    let amount = ui::press::press(ui::line(look, Role::CardTitle, Ink::Text, amount))
        .on_press(send(CostMsg::AskAmount))
        .padding(Padding::from([0.0, SP1]))
        .lit(look);
    let passes = row![
        ui::line(look, Role::Body, Ink::Text, "When a project passes "),
        amount,
        ui::line(look, Role::Body, Ink::Text, " in a week"),
    ]
    .align_y(Vertical::Center);
    let switched = |words: Element<'static, Msg>, on: bool, message: fn(bool) -> CostMsg| {
        row![
            container(words).width(Length::Fill),
            ui::toggle(look, on, move |on| send(message(on))),
        ]
        .spacing(SP3)
        .align_y(Vertical::Center)
    };
    let body = column![
        ui::line(look, Role::CardTitle, Ink::Text, "Tell me early"),
        switched(passes.into(), tell.project_on, CostMsg::WarnProject),
        switched(
            ui::tc(
                look,
                Role::Body,
                Ink::Text,
                "When a limit will run out before it resets"
            )
            .into(),
            tell.limits_on,
            CostMsg::WarnLimits,
        ),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "A message only. It never stops a session."
        ),
    ]
    .spacing(SP3);
    ui::card(look, body).width(Length::Fill).into()
}

/// The overview as the page shows it, top to bottom.
pub(super) fn overview(
    app: &App,
    look: &Look,
    data: &CostData,
    width: f32,
) -> Element<'static, Msg> {
    let day = by_project(app, look, data);
    let tell = tell_me(app, look);
    let pair: Element<'static, Msg> = if width < super::usage::NARROW {
        column![day, tell].spacing(SP4).into()
    } else {
        row![day, tell].spacing(SP4).into()
    };
    column![
        figure_rows(app, look, data, width),
        per_day(app, look, data),
        pair
    ]
    .spacing(SP4)
    .into()
}
