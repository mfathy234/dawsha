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
    let mut trailing: Vec<Element<'static, Msg>> = vec![
        dash::pulse_pill(&look, p.needs, groups.needs.len(), "need you", true),
        dash::pulse_pill(&look, p.working, groups.working.len(), "working", false),
        dash::pulse_pill(&look, p.done, groups.done.len(), "done", false),
    ];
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

/// Welcome: the greeting, today's progress and what needs the person.
pub(super) fn welcome_card(
    app: &App,
    groups: &CardGroups,
    cell: Cell,
    p: Palette,
) -> Element<'static, Msg> {
    let total = groups.len();
    let done = groups.done.len();
    let summary = (done, total, all_limits(app));
    let look = Look::new(p);
    let live = if !groups.needs.is_empty() {
        let needs = match groups.needs.len() {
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
    let dot = if !groups.needs.is_empty() {
        p.needs
    } else if !groups.working.is_empty() {
        p.working
    } else {
        look.anchor_muted
    };
    let needs = groups
        .needs
        .first()
        .map(|card| (card.pane, card.title.clone()));
    let attention = !groups.needs.is_empty();
    let rows = cell.rows;
    let body = iced::widget::responsive(move |size| {
        // Greeting, gap, the state pill with its dot and padding, gap, the field.
        let needed = ui::text_width(greeting(Local::now().hour()), Role::Display, None)
            + ui::text_width(&live, Role::Caption, None)
            + 2.0 * ui::tokens::SP3
            + 33.0
            + SEARCH;
        let hello = row![
            ui::tc(
                &look,
                Role::Display,
                Ink::Anchor,
                greeting(Local::now().hour())
            ),
            dash::glow_pill(&look, live.clone(), Some(dot), attention),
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
        let button = ui::text_width("Go there", Role::Label, None) + 2.0 * ui::tokens::SP3;
        let room = size.width - 2.0 * ui::tokens::SP5 - button - ui::tokens::SP3 - 40.0;
        let bottom: Element<'static, Msg> = match &needs {
            Some((pane, title)) => row![
                dash::glow_pill(
                    &look,
                    ui::fit_width(
                        &format!("Needs you: {}", ui::joined(&ui::fit_text(title, 48))),
                        room,
                        Role::Caption,
                        None
                    ),
                    Some(p.needs),
                    true
                ),
                ui::btn(&look, Kind::Inverse, "Go there")
                    .size(ui::Size::Sm)
                    .on_press(Msg::HomeOpen(*pane)),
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
            stat_box(&look, &summary),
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
    let count = column![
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
    .spacing(ui::tokens::SP1);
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
        row![count, meter].spacing(18).align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .into()
}
