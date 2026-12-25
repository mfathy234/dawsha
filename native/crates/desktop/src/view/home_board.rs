//! The top of the Home board: the header with the greeting, and the Welcome card.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::home::CardGroups;
use crate::home_layout::Cell;
use crate::home_limits::{agent_cards, installed, limit_cards, with_installed, LimitCard};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, dash, icons, BarSize, Ink, Kind, Level, Look, Role, Tile};
use chrono::{Local, Timelike};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

/// The search field's width; it takes a line of its own when the greeting leaves less.
const SEARCH: f32 = 300.0;

fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=4 => "Working late",
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// The header: the greeting and date, the counts by state, the clock and Customize.
pub(super) fn board_header(
    app: &App,
    groups: &CardGroups,
    width: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = Local::now();
    // The Welcome card tells the same; without it the header does, and only what there is.
    let welcomed = app
        .settings
        .home_layout
        .widgets
        .iter()
        .any(|widget| widget.id == "welcome");
    let mut trailing: Vec<Element<'static, Msg>> = [
        (p.needs, groups.needs.len(), "need you", true),
        (p.working, groups.working.len(), "working", false),
        (p.done, groups.done.len(), "done", false),
    ]
    .into_iter()
    .filter(|(_, count, ..)| !welcomed && *count > 0)
    .map(|(color, count, words, calls)| dash::pulse_pill(&look, color, count, words, calls))
    .collect();
    if width >= 640.0 {
        trailing.push(
            container(ui::t(
                &look,
                Role::Body,
                now.format(crate::home_clock::pattern()).to_string(),
            ))
            .padding([0.0, ui::tokens::SP2])
            .into(),
        );
    }
    let editing = app.home.board.editing;
    trailing.push(
        ui::btn(&look, Kind::Ghost, "Customize")
            .icon(icons::LAYOUT)
            .on_press(Msg::HomeBoard(HomeBoardMsg::Customize(!editing)))
            .into(),
    );
    dash::page_header(
        &look,
        greeting(now.hour()),
        now.format("%A, %B %-d").to_string(),
        trailing,
        width < 720.0,
    )
}

/// The accounts' and the other agents' limit cards, in the order Home lists them.
pub(super) fn all_limits(app: &App) -> Vec<LimitCard> {
    let now = now_millis();
    let mut cards = app
        .panel
        .accounts
        .view
        .as_ref()
        .map_or_else(Vec::new, |view| limit_cards(view, now));
    cards.extend(agent_cards(app.other_limits.known.as_ref(), now));
    with_installed(cards, installed().unwrap_or_default())
}

/// Welcome: what is going on now, today's progress and the one thing to do next.
pub(super) fn welcome_card(
    app: &App,
    groups: &CardGroups,
    cell: Cell,
    p: Palette,
) -> Element<'static, Msg> {
    let total = groups.len();
    // Today's sessions, the closed ones too; the open ones until the day was read.
    let (done, today) = super::home_day::day_progress(app).unwrap_or((groups.done.len(), total));
    let summary = (done, today, all_limits(app));
    let told = today > 0 || summary.2.iter().any(|card| card.lead.is_some());
    let look = Look::new(p);
    let asking = app.orch_asks().count();
    let needing = groups.needs.len() + asking;
    let live = if needing > 0 {
        let needs = match needing {
            1 => "1 needs you".to_string(),
            many => format!("{many} need you"),
        };
        match groups.working.len() {
            0 => needs,
            working => format!("{working} working · {needs}"),
        }
    } else if !groups.working.is_empty() {
        format!("{} working", groups.working.len())
    } else if total > 0 {
        format!("{total} open")
    } else {
        "All quiet".to_string()
    };
    let dot = if needing > 0 {
        p.needs
    } else if !groups.working.is_empty() {
        p.working
    } else {
        look.anchor_muted
    };
    let next = groups
        .needs
        .first()
        .map(|card| {
            (
                format!("Needs you: {}", ui::joined(&ui::fit_text(&card.title, 48))),
                "Go there",
                Msg::HomeOpen(card.pane),
            )
        })
        .or_else(|| {
            app.orch_asks().next().map(|(run, question)| {
                (
                    format!("Needs you: {}", ui::joined(&ui::fit_text(question, 48))),
                    "Go there",
                    Msg::OrchUi(crate::orch::OrchUiMsg::Open(run.id.clone())),
                )
            })
        })
        .or_else(|| {
            super::home_quiet::last_session(app, groups).map(|entry| {
                (
                    format!(
                        "Last session: {}",
                        ui::joined(&ui::fit_text(&entry.session.title, 48))
                    ),
                    "Resume",
                    Msg::Resume(entry.clone()),
                )
            })
        });
    let attention = needing > 0;
    let rows = cell.rows;
    let body = iced::widget::responsive(move |size| {
        // The dot, the words, gap, the field.
        let needed =
            ui::text_width(&live, Role::Display, None) + 2.0 * ui::tokens::SP3 + 10.0 + SEARCH;
        let hello = row![
            dash::state_dot(dot),
            ui::tc(&look, Role::Display, Ink::Anchor, live.clone()),
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Vertical::Center);
        let search = dash::glow_search(
            &look,
            "Search sessions, files, commands",
            "Ctrl K",
            Msg::Commands(crate::app::palette::CommandMsg::Open),
        );
        let head: Element<'static, Msg> = if size.width - 2.0 * ui::tokens::SP5 >= needed {
            row![
                hello,
                Space::new().width(Length::Fill),
                container(search).width(Length::Fixed(SEARCH))
            ]
            .align_y(Vertical::Center)
            .into()
        } else {
            column![
                hello,
                container(container(search).width(Length::Fixed(SEARCH))).align_right(Length::Fill)
            ]
            .spacing(ui::tokens::SP2)
            .into()
        };
        // The pill gives up words before "Go there" loses any.
        let verb = next.as_ref().map_or("", |(_, verb, _)| *verb);
        let button = ui::text_width(verb, Role::Label, None) + 2.0 * ui::tokens::SP3;
        let room = size.width - 2.0 * ui::tokens::SP5 - button - ui::tokens::SP3 - 40.0;
        let bottom: Element<'static, Msg> = match &next {
            Some((words, verb, open)) => row![
                dash::glow_pill(
                    &look,
                    ui::fit_width(words, room, Role::Caption, None),
                    attention.then_some(p.needs),
                    attention
                ),
                ui::btn(&look, Kind::Inverse, *verb)
                    .size(ui::Size::Sm)
                    .on_press(open.clone()),
            ]
            .spacing(ui::tokens::SP3)
            .align_y(Vertical::Center)
            .into(),
            None => dash::glow_pill(&look, "Nothing needs you right now", None, false),
        };
        let gap = if rows >= 4 && size.height > 250.0 {
            ui::tokens::SP3
        } else {
            ui::tokens::SP2
        };
        column![
            head,
            Space::new().height(Length::Fill),
            // Nothing counted and no limit known: an empty bar says nothing.
            told.then(|| stat_box(&look, &summary)),
            Space::new().height(Length::Fill),
            bottom
        ]
        .spacing(gap)
        .padding([ui::tokens::SP4, ui::tokens::SP5])
        .into()
    });
    dash::glow_card(&look, !app.home.board.editing, body)
}

/// Today's sessions beside the limits' leading window.
fn stat_box(
    look: &Look,
    (done, total, limits): &(usize, usize, Vec<LimitCard>),
) -> Element<'static, Msg> {
    let count = (*total > 0).then(|| {
        column![
            row![
                ui::tc(look, Role::MetricXl, Ink::Anchor, done.to_string()),
                ui::tc(
                    look,
                    Role::Body,
                    Ink::AnchorMuted,
                    format!("/ {total} done today")
                )
            ]
            .spacing(6)
            .align_y(Vertical::Bottom),
            ui::tc(
                look,
                Role::Secondary,
                Ink::AnchorMuted,
                format!("{total} session{}", if *total == 1 { "" } else { "s" })
            ),
        ]
        .spacing(ui::tokens::SP1)
    });
    let leads = limits
        .iter()
        .filter_map(|card| card.lead.as_ref().map(|lead| (card.name.as_str(), lead)));
    let top = leads.clone().map(|(_, lead)| lead.percent).max();
    let value = top.map(|percent| f32::from(percent) / 100.0);
    let facts: Element<'static, Msg> = if top.is_none() {
        ui::tc(
            look,
            Role::Secondary,
            Ink::AnchorMuted,
            "No limits reported yet",
        )
        .into()
    } else {
        leads
            .take(3)
            .fold(Column::new(), |list, (name, lead)| {
                let reset = if lead.reset.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", lead.reset.to_lowercase())
                };
                list.push(
                    row![
                        container(ui::fill_line(
                            look,
                            Role::Secondary,
                            Ink::AnchorMuted,
                            format!("{} {}", ui::joined(name), lead.label),
                        ))
                        .width(Length::Fill),
                        ui::line(
                            look,
                            Role::Secondary,
                            Ink::Anchor,
                            format!("{}%{reset}", lead.percent),
                        ),
                    ]
                    .spacing(ui::tokens::SP2),
                )
            })
            .into()
    };
    let meter = column![
        dash::edged_bar(
            look,
            value,
            BarSize::Hero,
            Level::of(value.unwrap_or(0.0)),
            true
        ),
        facts
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fill);
    ui::tile(
        look,
        Tile::Anchor,
        row![]
            .push(count)
            .push(meter)
            .spacing(18)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .into()
}
