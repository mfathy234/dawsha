//! What Home shows when little is going on: how few rows a quiet card needs, and the last sessions to go on with.

use super::home_board::all_limits;
use super::home_day::day_count;
use super::home_lists::past_row;
use crate::app::{App, Msg, ResumeEntry};
use crate::home::CardGroups;
use crate::home_layout::Cell;
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::Column;
use iced::Element;

/// The most past sessions a quiet card lists.
const PAST: usize = 6;
/// A card's head, its two lines of words and the space under its list.
const AROUND: f32 = 118.0;
/// One past session in a list, with the gap under it.
const PAST_ROW: f32 = 54.0;
/// The hours over the day's lanes and the counts under them, with the card's head.
const DAY_AROUND: f32 = 128.0;
/// One lane of the day with the air round it.
const DAY_LANE: f32 = 56.0;
/// The fewest rows a day with sessions takes.
const DAY_LEAST: u16 = 4;
/// The fewest rows of a day of tokens, and the columns it must cover for its total to stand beside the chart.
const TOKENS_LEAST: u16 = 3;
pub(super) const TOKENS_WIDE: u16 = 7;
/// One stacked limit card with the gap under it.
const LIMIT_CARD: f32 = 158.0;

/// Whether the arrangement holds the card `id`.
fn holds(app: &App, id: &str) -> bool {
    app.settings.home_layout.widgets.iter().any(|w| w.id == id)
}

/// The past sessions that are not open now, newest first, each once.
pub(super) fn closed(app: &App) -> impl Iterator<Item = &ResumeEntry> {
    let mut seen = std::collections::HashSet::new();
    app.home.cards.resume.iter().flatten().filter(move |entry| {
        seen.insert(entry.session.id.as_str())
            && !app
                .panes
                .iter()
                .any(|pane| pane.agent_session.as_deref() == Some(entry.session.id.as_str()))
    })
}

fn past(app: &App) -> impl Iterator<Item = &ResumeEntry> {
    closed(app).take(PAST)
}

/// The session the Welcome card offers to go on with, while nothing is open.
pub(super) fn last_session<'a>(app: &'a App, groups: &CardGroups) -> Option<&'a ResumeEntry> {
    groups.is_empty().then(|| past(app).next()).flatten()
}

/// The past sessions the card `id` lists in place of its own content; each is offered in one place only.
fn offered<'a>(app: &'a App, groups: &CardGroups, id: &str) -> Vec<&'a ResumeEntry> {
    let quiet_day = holds(app, "day") && day_count(app) == Some(0);
    let host = if quiet_day { "day" } else { "needs" };
    if holds(app, "resume") || host != id {
        return Vec::new();
    }
    let told = usize::from(holds(app, "welcome") && last_session(app, groups).is_some());
    past(app).skip(told).collect()
}

/// `words`, then as many past sessions as the card's rows have room for.
pub(super) fn with_past(
    app: &App,
    groups: &CardGroups,
    id: &str,
    words: &'static str,
    height: f32,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let room = ((height - AROUND) / PAST_ROW).floor().max(0.0) as usize;
    let entries = offered(app, groups, id);
    let mut list = Column::new().spacing(ui::tokens::SP2);
    if entries.is_empty() || room == 0 {
        return list.push(ui::empty_line(&look, words)).into();
    }
    list = list.push(ui::empty_line(&look, words)).push(ui::tc(
        &look,
        Role::Secondary,
        Ink::Text2,
        "Pick up where you left off",
    ));
    let now = std::time::SystemTime::now();
    let rows = entries
        .into_iter()
        .take(room)
        .fold(Column::new().spacing(2), |rows, entry| {
            rows.push(past_row(app, &look, entry, now))
        });
    list.push(rows).into()
}

/// The rows the card `id` could do with while it has little to show; empty for a card that keeps its size.
pub(super) fn rows_needed(
    app: &App,
    groups: &CardGroups,
    id: &str,
    cell: Cell,
    (row, gap): (f32, f32),
) -> Vec<u16> {
    let rows_for = |height: f32| (((height + gap) / (row + gap)).ceil() as u16).max(2);
    let past = |shown: usize| rows_for(AROUND + shown as f32 * PAST_ROW);
    let home = &app.home;
    match id {
        // The whole list, in the card that is the day's largest.
        "day" => match (day_count(app), offered(app, groups, id).len()) {
            (None, _) => Vec::new(),
            (Some(0), 0) => vec![2],
            (Some(0), count) => vec![past(count).min(cell.rows)],
            (Some(lanes), _) => {
                let rows = rows_for(DAY_AROUND + lanes as f32 * DAY_LANE);
                (rows.max(DAY_LEAST).min(cell.rows)..=cell.rows).collect()
            }
        },
        // As many as fill the room the cards beside it leave.
        "needs" if groups.needs.is_empty() => {
            let count = offered(app, groups, id).len();
            (1..=count).map(past).chain([2]).collect()
        }
        "pr" if home
            .pr
            .as_ref()
            .is_some_and(|load| load.listed.is_empty() && load.error.is_none()) =>
        {
            vec![2]
        }
        "tokens"
            if home.usage_error.is_none()
                && home
                    .usage
                    .as_ref()
                    .is_some_and(|usage| usage.hourly.iter().sum::<f64>() <= 0.0) =>
        {
            vec![2]
        }
        // The chart can give up a row to a longer day or list above it.
        "tokens" if cell.span >= TOKENS_WIDE && cell.rows > TOKENS_LEAST => {
            (TOKENS_LEAST..=cell.rows).collect()
        }
        "upnext" if super::home_upnext::is_empty(app) => vec![2],
        "sessions" if groups.is_empty() => vec![2],
        "limits" if !super::home_limits::side_by_side(cell) => {
            let cards = all_limits(app).len().max(1);
            let rows = rows_for(cards as f32 * LIMIT_CARD - gap);
            if rows < cell.rows {
                (rows..=cell.rows).collect()
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}
