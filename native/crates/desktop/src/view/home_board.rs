//! The top of the Home board: the first row with the greeting, the search and the clock, then the hero with what is
//! happening now, the one thing that needs the user, today's progress and the companion.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::home::CardGroups;
use crate::home_limits::{agent_cards, installed, limit_cards, with_installed, LimitCard};
use crate::home_needs::{needs_ask, WAITING_TEXT};
use crate::home_peek::reading_tail;
use crate::pane::{status_tail, STATUS_TAIL_ROWS};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, dash, icons, BarSize, Ink, Kind, Level, Look, Role};
use chrono::{Local, Timelike};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length, Padding};

use super::home_edit::remove_tool;
use super::home_marks::{agent_mark, icon_mark};
use super::home_pip::{companion, PetForm};

/// The search field's width in the first row.
const SEARCH: f32 = 320.0;
/// From this width the search stands in the first row, under it otherwise.
const ONE_ROW: f32 = 820.0;
/// From this width the companion has its own column with the bubble beside it.
const PET_WIDE: f32 = 920.0;
/// From this width the companion stands beside the rest, under it otherwise.
const PET_BESIDE: f32 = 640.0;
/// From this width the card that needs the user and today's progress share a row.
const SIDE_BY_SIDE: f32 = 720.0;
/// Under this width the count stands over the limit bars.
const METERS_UNDER: f32 = 400.0;
const ASK: f32 = 600.0;
const TODAY: f32 = 456.0;
const HERO_ROW: f32 = 104.0;
const METER_NAME: f32 = 112.0;
const METER_VALUE: f32 = 40.0;
/// The most limits the hero lists.
const METERS: usize = 3;

fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=4 => "Working late",
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// The first row: the greeting and date, the search, the clock and Customize.
pub(super) fn board_header(
    app: &App,
    groups: &CardGroups,
    width: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let now = Local::now();
    let mut words = row![ui::line(
        &look,
        Role::Label,
        Ink::Text,
        greeting(now.hour())
    )]
    .spacing(ui::tokens::SP4)
    .align_y(Vertical::Center);
    if width >= 440.0 {
        words = words.push(ui::line(
            &look,
            Role::Body,
            Ink::Text2,
            now.format("%A, %B %-d").to_string(),
        ));
    }
    let mut first = row![words, Space::new().width(Length::Fill)]
        .spacing(ui::tokens::SP4)
        .align_y(Vertical::Center);
    // The hero tells the same; without it the first row does, and only what there is.
    if !app.settings.home_layout.has("welcome") {
        for (color, count, words, calls) in [
            (p.needs, groups.needs.len(), "need you", true),
            (p.working, groups.working.len(), "working", false),
            (p.done, groups.done.len(), "done", false),
        ] {
            if count > 0 {
                first = first.push(dash::pulse_pill(&look, color, count, words, calls));
            }
        }
    }
    let search = dash::hero_search(
        &look,
        "Search sessions, files, commands",
        "Ctrl K",
        Msg::Commands(crate::app::palette::CommandMsg::Open),
    );
    let one_row = width >= ONE_ROW;
    let mut under = None;
    if one_row {
        first = first.push(container(search).width(Length::Fixed(SEARCH)));
    } else {
        under = Some(container(search).max_width(SEARCH * 1.5));
    }
    if width >= PET_BESIDE {
        first = first.push(ui::line(
            &look,
            Role::Label,
            Ink::Text,
            now.format(crate::home_clock::pattern()).to_string(),
        ));
    }
    let editing = app.home.board.editing;
    first = first.push(
        ui::btn(&look, Kind::Ghost, "Customize")
            .icon(icons::LAYOUT)
            .on_press(Msg::HomeBoard(HomeBoardMsg::Customize(!editing))),
    );
    column![container(first)
        .height(Length::Fixed(40.0))
        .align_y(Vertical::Center)]
    .push(under)
    .spacing(ui::tokens::SP2)
    .padding(Padding {
        top: ui::tokens::SP6,
        right: ui::tokens::SP7,
        left: ui::tokens::SP7,
        bottom: 0.0,
    })
    .into()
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

/// The status line, the card and today's progress, with the companion at their right on the cards' top edge.
/// Nothing when both the Welcome and the companion's part were taken off Home.
pub(super) fn hero(
    app: &App,
    groups: &CardGroups,
    width: f32,
    p: Palette,
) -> Option<Element<'static, Msg>> {
    let layout = &app.settings.home_layout;
    let welcomed = layout.has("welcome");
    let pet = layout.has("pip");
    let form = match () {
        _ if !welcomed => PetForm::Row,
        _ if width >= PET_WIDE => PetForm::Wide,
        _ if width >= PET_BESIDE => PetForm::Tall,
        _ => PetForm::Row,
    };
    let pet = pet.then(|| companion(app, groups, form, width, p));
    let main_width = match &pet {
        Some((_, taken)) if welcomed && form != PetForm::Row => width - taken - ui::tokens::SP7,
        _ => width,
    };
    let main = welcomed.then(|| status(app, groups, main_width, p));
    Some(match (main, pet) {
        (None, None) => return None,
        (Some(main), None) => main,
        (None, Some((pet, _))) => pet,
        (Some(main), Some((pet, _))) if form == PetForm::Row => {
            column![main, pet].width(Length::Fill).into()
        }
        (Some(main), Some((pet, _))) => row![container(main).width(Length::Fill), pet]
            .spacing(ui::tokens::SP7)
            .align_y(Vertical::Bottom)
            .into(),
    })
}

/// How many sessions wait, counting a mission run's questions.
fn needing(app: &App, groups: &CardGroups) -> usize {
    groups.needs.len() + app.orch_asks().count()
}

fn headline(needing: usize, working: usize, open: usize) -> (String, Option<String>) {
    match (needing, working, open) {
        (0, 0, 0) => ("All quiet".to_string(), None),
        (0, 0, open) => (format!("{open} open"), None),
        (0, working, open) => (format!("{working} working"), Some(format!("· {open} open"))),
        (needing, working, _) => (
            match needing {
                1 => "1 needs you".to_string(),
                many => format!("{many} need you"),
            },
            (working > 0).then(|| format!("· {working} working")),
        ),
    }
}

fn status(app: &App, groups: &CardGroups, width: f32, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let waiting = needing(app, groups);
    let (first, then) = headline(waiting, groups.working.len(), groups.len());
    let dot = match (waiting, groups.working.len()) {
        (0, 0) => look.p.text3,
        (0, _) => look.p.working,
        _ => look.second_fill,
    };
    let mut line = row![dash::state_dot(dot), ui::t(&look, Role::Hero, first)]
        .spacing(ui::tokens::SP4)
        .align_y(Vertical::Center);
    if let Some(then) = then {
        line = line.push(ui::tc(&look, Role::Hero, Ink::Text2, then));
    }
    let mut head = row![container(line.wrap()).width(Length::Fill)].align_y(Vertical::Center);
    if app.home.board.editing {
        head = head.push(remove_tool("welcome", app.settings.pip.who, p));
    }
    let side = width >= SIDE_BY_SIDE;
    let ask_width = if side {
        ((width - ui::tokens::SP4) / 2.0).min(ASK)
    } else {
        width.min(ASK)
    };
    let ask = dash::hero_card(&look, HERO_ROW, ask_card(app, groups, ask_width, p));
    let ask = container(ask).width(Length::Fill).max_width(ASK);
    let today_width = if side {
        (width - ui::tokens::SP4 - ask_width).min(TODAY)
    } else {
        width.min(TODAY)
    };
    let today = today_box(app, groups, today_width, p)
        .map(|today| container(today).width(Length::Fill).max_width(TODAY));
    let cards: Element<'static, Msg> = if side {
        row![ask]
            .push(today)
            .spacing(ui::tokens::SP4)
            .align_y(Vertical::Center)
            .into()
    } else {
        column![ask].push(today).spacing(ui::tokens::SP4).into()
    };
    column![head, cards]
        .spacing(ui::tokens::SP6)
        .width(Length::Fill)
        .padding(Padding {
            top: ui::tokens::SP4,
            bottom: ui::tokens::SP7,
            ..Padding::ZERO
        })
        .into()
}

/// What the card under the status line is about.
struct Ask {
    mark: Element<'static, Msg>,
    title: String,
    project: String,
    words: String,
    actions: Vec<Element<'static, Msg>>,
}

/// The room a card's mark, padding and gaps take beside its words.
const ASK_AROUND: f32 = 120.0;

fn ask_card(app: &App, groups: &CardGroups, width: f32, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let ask = what_to_ask(app, groups, p);
    let taken: f32 = ask.actions.len() as f32 * 104.0;
    let room = (width - ASK_AROUND - taken).max(80.0);
    let project_width = if ask.project.is_empty() {
        0.0
    } else {
        ui::text_width(&ask.project, Role::Secondary, None).min(room * 0.4) + ui::tokens::SP2
    };
    let title = ui::fit_width(&ask.title, room - project_width, Role::SectionTitle, None);
    let mut name = row![ui::line(
        &look,
        Role::SectionTitle,
        Ink::Text,
        ui::joined(&title)
    )]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Bottom);
    if project_width > 0.0 {
        let project = ui::fit_width(&ask.project, project_width, Role::Secondary, None);
        name = name.push(ui::line(&look, Role::Secondary, Ink::Text2, project));
    }
    let words = column![
        name,
        ui::fill_line(&look, Role::Body, Ink::Text2, ask.words)
    ]
    .spacing(ui::tokens::SP1)
    .width(Length::Fill);
    ask.actions
        .into_iter()
        .fold(
            row![ask.mark, words]
                .spacing(ui::tokens::SP4)
                .align_y(Vertical::Center),
            |line, action| line.push(action),
        )
        .into()
}

/// The first waiting session, else a mission run's question, else the last session, else that all is well.
fn what_to_ask(app: &App, groups: &CardGroups, p: Palette) -> Ask {
    let look = Look::new(p);
    if let Some(card) = groups.needs.first() {
        return waiting_session(app, card.pane, &card.title, card.agent, p);
    }
    if let Some((run, question)) = app.orch_asks().next() {
        let open = Msg::OrchUi(crate::orch::OrchUiMsg::Open(run.id.clone()));
        return Ask {
            mark: icon_mark(&look, icons::CHECK),
            title: "A mission run needs you".to_string(),
            project: String::new(),
            words: question.to_string(),
            actions: vec![dash::hero_button(&look, "Go there", open)],
        };
    }
    let new_session = || {
        ui::btn(&look, Kind::Primary, "New session")
            .icon(icons::PLUS)
            .on_press(Msg::ToggleNew)
            .into()
    };
    if let Some(entry) = super::home_quiet::last_session(app, groups) {
        return Ask {
            mark: icon_mark(&look, icons::TERMINAL),
            title: entry.session.title.clone(),
            project: String::new(),
            words: "Last session".to_string(),
            actions: vec![
                ui::btn(&look, Kind::Default, "Resume")
                    .on_press(Msg::Resume(entry.clone()))
                    .into(),
                new_session(),
            ],
        };
    }
    let words = if groups.is_empty() {
        "Start a session to begin.".to_string()
    } else if groups.working.is_empty() {
        "Your sessions are waiting for their next prompt.".to_string()
    } else {
        format!(
            "{} will tell you when a session asks.",
            app.settings.pip.who.name()
        )
    };
    Ask {
        mark: icon_mark(&look, icons::CHECK),
        title: "Nothing needs you right now".to_string(),
        project: String::new(),
        words,
        actions: if groups.is_empty() {
            vec![new_session()]
        } else {
            Vec::new()
        },
    }
}

fn waiting_session(app: &App, at: usize, title: &str, agent: &str, p: Palette) -> Ask {
    let look = Look::new(p);
    let pane = app.panes.get(at);
    let asked =
        pane.and_then(|pane| needs_ask(&status_tail(&reading_tail(pane, STATUS_TAIL_ROWS))));
    let agent = agent.split_whitespace().next().unwrap_or(agent);
    let words = match asked {
        Some(asked) => match asked.strip_prefix("Run ") {
            Some(command) => format!("{agent} asks to run {}", command.trim_end_matches('?')),
            None => format!("{agent} asks: {asked}"),
        },
        None => WAITING_TEXT.to_string(),
    };
    let project = pane
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| crate::cli::project_name(app, &launch.cwd))
        .unwrap_or_default();
    Ask {
        mark: pane.map_or_else(
            || icon_mark(&look, icons::TERMINAL),
            |pane| agent_mark(&look, pane.kind, app.settings.theme),
        ),
        title: title.to_string(),
        project,
        words,
        actions: vec![dash::hero_button(&look, "Go there", Msg::HomeOpen(at))],
    }
}

/// Today's sessions beside each limit's leading window; nothing while there is neither.
fn today_box(
    app: &App,
    groups: &CardGroups,
    width: f32,
    p: Palette,
) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    // Today's sessions, the closed ones too; the open ones until the day was read.
    let (done, total) =
        super::home_day::day_progress(app).unwrap_or((groups.done.len(), groups.len()));
    let limits = all_limits(app);
    // Nothing counted and no limit known: an empty bar says nothing.
    if total == 0 && !limits.iter().any(|card| card.lead.is_some()) {
        return None;
    }
    let count = (total > 0).then(|| {
        row![
            ui::t(&look, Role::Display, done.to_string()),
            ui::tc(
                &look,
                Role::Body,
                Ink::Text2,
                format!("of {total} done today")
            )
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Bottom)
    });
    let meters = meters(&look, &limits);
    let inside: Element<'static, Msg> = if width >= METERS_UNDER {
        row![]
            .push(count)
            .push(meters)
            .spacing(ui::tokens::SP6)
            .align_y(Vertical::Center)
            .into()
    } else {
        column![]
            .push(count)
            .push(meters)
            .spacing(ui::tokens::SP2)
            .into()
    };
    Some(
        container(inside)
            .padding(Padding {
                left: ui::tokens::SP4,
                right: ui::tokens::SP2,
                ..Padding::ZERO
            })
            .into(),
    )
}

fn meters(look: &Look, limits: &[LimitCard]) -> Element<'static, Msg> {
    let leads: Vec<_> = limits
        .iter()
        .filter_map(|card| card.lead.as_ref().map(|lead| (card.name.as_str(), lead)))
        .take(METERS)
        .collect();
    if leads.is_empty() {
        return ui::tc(look, Role::Secondary, Ink::Text2, "No limits reported yet").into();
    }
    leads
        .into_iter()
        .fold(
            Column::new().spacing(ui::tokens::SP2),
            |list, (name, lead)| {
                let value = f32::from(lead.percent.min(100)) / 100.0;
                let line = row![
                    container(ui::fill_line(
                        look,
                        Role::Secondary,
                        Ink::Text2,
                        format!("{} {}", ui::joined(name), lead.label),
                    ))
                    .width(Length::Fixed(METER_NAME)),
                    ui::bar(look, Some(value), BarSize::Lg, Level::of(value), false),
                    container(ui::line(
                        look,
                        Role::Secondary,
                        Ink::Text,
                        format!("{}%", lead.percent),
                    ))
                    .width(Length::Fixed(METER_VALUE))
                    .align_right(Length::Fixed(METER_VALUE)),
                ]
                .spacing(ui::tokens::SP4)
                .align_y(Vertical::Center);
                if lead.reset.is_empty() {
                    list.push(line)
                } else {
                    list.push(ui::tip_on(look, line, lead.reset.clone()))
                }
            },
        )
        .width(Length::Fill)
        .into()
}
