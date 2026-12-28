//! The Usage page's lists: cost by session, and by release of one project.

use crate::app::pages::{release_project, CostMsg, PageMsg, UsageMsg};
use crate::app::{App, Msg};
use crate::cost_page::{CostData, SessionRow};
use crate::format::cost_text;
use crate::pane::Kind;
use crate::ui::tokens::{R_TAB, SP1, SP2, SP3, SP4};
use crate::ui::{self, BarSize, Ink, Level, Look, Role};
use dawsha_usage::agent::Agent;
use dawsha_usage::charge::Work;
use dawsha_usage::ledger::{Amount, Release};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::button::{Status, Style};
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Background, Border, Element, Length, Padding};

const HELPERS: f32 = 70.0;
const AMOUNT: f32 = 80.0;
const VERSION: f32 = 90.0;
const PART: f32 = 180.0;
/// Under this content width the release table leaves out what each release holds.
const WORDS_FROM: f32 = 680.0;

fn send(message: CostMsg) -> Msg {
    Msg::Page(PageMsg::Usage(UsageMsg::Cost(message)))
}

fn cell<'a>(look: &Look, ink: Ink, value: String, width: f32) -> Element<'a, Msg> {
    container(ui::line(look, Role::MonoSm, ink, value))
        .width(Length::Fixed(width))
        .align_x(Horizontal::Right)
        .into()
}

fn head<'a>(look: &Look, words: &'static str, width: Length, right: bool) -> Element<'a, Msg> {
    let side = if right {
        Horizontal::Right
    } else {
        Horizontal::Left
    };
    container(ui::line(look, Role::Secondary, Ink::Text3, words))
        .width(width)
        .align_x(side)
        .into()
}

/// A row of a table that can be pressed; the open one stays filled.
fn pressed<'a>(look: &Look, cells: Row<'a, Msg>, on: bool, message: Msg) -> Element<'a, Msg> {
    let (hover, fill) = (look.hover, look.fill_neutral);
    ui::press::press(cells.spacing(SP3).align_y(Vertical::Center))
        .on_press(message)
        .width(Length::Fill)
        .padding(Padding::from([SP2, SP3]))
        .row()
        .style(move |_, status| {
            let lit = matches!(status, Status::Hovered | Status::Pressed);
            let shown = if on { Some(fill) } else { lit.then_some(hover) };
            Style {
                background: shown.map(Background::Color),
                border: Border {
                    radius: R_TAB.into(),
                    ..Border::default()
                },
                ..Style::default()
            }
        })
        .into()
}

fn headings<'a>(cells: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(Row::with_children(cells).spacing(SP3))
        .padding(Padding::from([2.0, SP3]))
        .into()
}

/// A labelled bar and its money, as parts of a whole.
fn part<'a>(look: &Look, label: String, amount: Amount, whole: f64) -> Element<'a, Msg> {
    let share = if whole > 0.0 {
        (amount.usd / whole) as f32
    } else {
        0.0
    };
    row![
        container(ui::fill_line(look, Role::Body, Ink::Text, label)).width(Length::Fixed(PART)),
        ui::bar(look, Some(share), BarSize::Sm, Level::Normal, false),
        cell(look, Ink::Text, cost_text(amount.cost()), AMOUNT),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center)
    .into()
}

fn kind_of(agent: Agent) -> Kind {
    match agent {
        Agent::Claude => Kind::Claude,
        Agent::Codex => Kind::Codex,
        Agent::Agy => Kind::Antigravity,
    }
}

fn session<'a>(
    app: &App,
    look: &Look,
    found: &SessionRow,
    at: usize,
    on: bool,
) -> Element<'a, Msg> {
    let words = column![
        ui::fill_line(look, Role::Label, Ink::Text, found.title.clone()),
        ui::fill_line(look, Role::Secondary, Ink::Text2, ui::ltr(&found.project)),
    ]
    .width(Length::Fill);
    let helpers = if found.used.helpers > 0 {
        found.used.helpers.to_string()
    } else {
        String::new()
    };
    let cells = row![
        row![
            super::super::home_marks::agent_mark(
                look,
                kind_of(found.used.agent),
                app.settings.theme
            ),
            words
        ]
        .spacing(SP3)
        .align_y(Vertical::Center)
        .width(Length::Fill),
        Space::new().width(HELPERS),
        cell(look, Ink::Text2, helpers, AMOUNT),
        cell(look, Ink::Text, cost_text(found.used.total.cost()), AMOUNT),
    ];
    pressed(look, cells, on, send(CostMsg::Session(at)))
}

pub(super) fn sessions(app: &App, look: &Look, data: &CostData) -> Element<'static, Msg> {
    let open = app.pages.usage.cost.session;
    let mut table = column![headings(vec![
        head(look, "Session", Length::Fill, false),
        head(look, "", Length::Fixed(HELPERS), false),
        head(look, "Helpers", Length::Fixed(AMOUNT), true),
        head(look, "Cost", Length::Fixed(AMOUNT), true),
    ])]
    .spacing(2);
    for (at, found) in data.sessions.iter().enumerate() {
        table = table.push(session(app, look, found, at, at == open));
        if at != open {
            continue;
        }
        let whole = found.used.total.usd;
        let parts = found
            .used
            .parts
            .iter()
            .map(|p| part(look, p.label.clone(), p.amount, whole));
        table = table.push(
            container(Column::with_children(parts).spacing(SP2)).padding(Padding {
                top: SP1,
                right: SP3,
                bottom: SP4,
                left: 44.0,
            }),
        );
    }
    if data.sessions.is_empty() {
        table = table.push(ui::empty_line(look, "No sessions in this range."));
    }
    if data.more > 0 {
        let words = format!(
            "And {} more that cost less. Export CSV has them all.",
            data.more
        );
        table = table.push(ui::tc(look, Role::Secondary, Ink::Text3, words));
    }
    ui::card(look, table).width(Length::Fill).into()
}

fn money<'a>(look: &Look, ink: Ink, amount: Amount, width: f32) -> Element<'a, Msg> {
    let words = if amount.tokens + amount.cache_read <= 0.0 {
        "none".to_string()
    } else {
        cost_text(amount.cost())
    };
    cell(look, ink, words, width)
}

fn release<'a>(look: &Look, found: &Release, at: usize, on: bool, words: bool) -> Element<'a, Msg> {
    let mut cells = row![container(ui::line(
        look,
        Role::CardTitle,
        Ink::Text,
        found.name.clone()
    ))
    .width(Length::Fixed(VERSION))];
    cells = if words {
        cells.push(
            container(ui::fill_line(
                look,
                Role::Body,
                Ink::Text,
                ui::ltr(&found.words),
            ))
            .width(Length::Fill),
        )
    } else {
        cells.push(Space::new().width(Length::Fill))
    };
    let cells = cells
        .push(money(look, Ink::Text2, found.main, AMOUNT))
        .push(money(look, Ink::Text2, found.claude, AMOUNT))
        .push(money(look, Ink::Text2, found.codex, AMOUNT))
        .push(money(look, Ink::Text, found.total, VERSION));
    pressed(look, cells, on, send(CostMsg::Release(at)))
}

/// The project's name, or a choice of projects when there is more than one.
fn which<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let known = crate::app::sidebar::projects(app);
    let shown = release_project(app);
    let name = known
        .iter()
        .find(|project| Some(&project.id) == shown.as_ref())
        .map_or_else(String::new, |project| project.name.clone());
    let title = ui::line(look, Role::CardTitle, Ink::Text, ui::ltr(&name));
    if known.len() < 2 {
        return title.into();
    }
    let choices = known
        .iter()
        .map(|project| ui::Choice::new(project.name.clone(), project.name.clone()))
        .collect();
    let picker = ui::select_field(look, choices, &name, 220.0, move |picked: String| {
        let id = known
            .iter()
            .find(|project| project.name == picked)
            .map(|project| project.id.clone());
        send(CostMsg::Project(id.unwrap_or_default()))
    });
    row![container(title).width(Length::Fill), Element::from(picker)]
        .align_y(Vertical::Center)
        .into()
}

fn went_on<'a>(look: &Look, found: &Release) -> Element<'a, Msg> {
    let name = if found.name == "Next" {
        "The next release".to_string()
    } else {
        found.name.clone()
    };
    let span = match (&found.since, found.name.as_str()) {
        (Some(since), "Next") => format!("since {since}"),
        _ => "whole release".to_string(),
    };
    let head = row![
        container(ui::line(
            look,
            Role::CardTitle,
            Ink::Text,
            format!("{name}, by what it went on")
        ))
        .width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text2, span),
    ];
    let parts = Work::ALL
        .iter()
        .zip(found.work)
        .map(|(work, amount)| part(look, work.label().to_string(), amount, found.total.usd));
    ui::card(
        look,
        column![head, Column::with_children(parts).spacing(SP3)].spacing(SP3),
    )
    .width(Length::Fill)
    .into()
}

pub(super) fn releases(app: &App, look: &Look, width: f32) -> Element<'static, Msg> {
    let state = &app.pages.usage.cost;
    let words = width >= WORDS_FROM;
    let rows = match &state.releases {
        None => return ui::loading(look, "Reading the project's tags and logs..."),
        Some(Err(why)) => {
            let card = column![which(app, look), ui::empty_line(look, why.clone())].spacing(SP3);
            return ui::card(look, card).width(Length::Fill).into();
        }
        Some(Ok(rows)) => rows,
    };
    let open = state.release.min(rows.len().saturating_sub(1));
    let mut table = column![headings(vec![
        head(look, "Release", Length::Fixed(VERSION), false),
        head(look, "", Length::Fill, false),
        head(look, "Main chat", Length::Fixed(AMOUNT), true),
        head(look, "Claude", Length::Fixed(AMOUNT), true),
        head(look, "Codex", Length::Fixed(AMOUNT), true),
        head(look, "Total", Length::Fixed(VERSION), true),
    ])]
    .spacing(2);
    for (at, found) in rows.iter().enumerate() {
        table = table.push(release(look, found, at, at == open, words));
    }
    let left_out: f64 = rows.iter().map(|row| row.total.unpriced).sum();
    let mut card = column![which(app, look), table].spacing(SP3);
    if left_out > 0.0 {
        let words = format!(
            "The totals leave out {} tokens with no price.",
            crate::format::format_tokens(left_out)
        );
        card = card.push(ui::tc(look, Role::Secondary, Ink::Text3, words));
    }
    let mut body = column![ui::card(look, card).width(Length::Fill)].spacing(SP4);
    match rows.get(open) {
        Some(found) => body = body.push(went_on(look, found)),
        None => body = body.push(ui::empty_line(look, "Add a project to see its releases.")),
    }
    body.into()
}
