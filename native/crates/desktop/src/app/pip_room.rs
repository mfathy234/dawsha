//! Where the companion may stand beside a question and where its card may go: never on rows that hold text, and the
//! card never over a pane's header, a message box or the question itself.

use super::{App, Layout};
use crate::layout::Rect;
use crate::pip_life::{walk_spot, Note};
use iced::Rectangle;

/// The air the companion keeps under the last row of text.
const UNDER_TEXT: f32 = 8.0;
/// The message box of a chat with the air around it.
const BOX: f32 = 100.0;
const GAP: f32 = 8.0;
/// About this many letters fit on one line of the card.
const CARD_LINE: usize = 36;

/// One pane on screen, in window points.
struct Shown {
    index: usize,
    rect: Rectangle,
    /// Its header with whatever stands under it before the screen.
    header: f32,
    /// The footer row and what stands over it below the screen.
    foot: f32,
}

fn shown(app: &App) -> Vec<Shown> {
    let (left, top) = (
        app.sidebar_width() + crate::theme::GAP,
        app.top_height() + crate::theme::GAP,
    );
    app.visible()
        .into_iter()
        .filter_map(|(index, rect): (usize, Rect)| {
            let session = app.panes.get(index)?.snapshot.session;
            let chrome = super::quiet::chrome(app, session);
            let foot = if app.live.footers.contains(&session) {
                crate::theme::PANE_FOOT
            } else {
                0.0
            };
            Some(Shown {
                index,
                rect: Rectangle {
                    x: left + rect.x,
                    y: top + rect.y,
                    width: rect.w,
                    height: rect.h,
                },
                header: chrome.header
                    + chrome.recap
                    + chrome.plan
                    + super::tabs::bar_height(app, index),
                foot: foot
                    + chrome.reply
                    + chrome.margin
                    + super::drawer::height(app, session, rect.h),
            })
        })
        .collect()
}

/// Where the last row with text of a terminal pane ends.
fn text_end(app: &App, pane: &Shown) -> Option<f32> {
    let terminal = app.panes.get(pane.index)?;
    let (skip, fit) = super::panes::rows_window(app, pane.index);
    let written = terminal
        .reading_lines()
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |row| row + 1);
    let rows = written.saturating_sub(skip).min(fit);
    Some(
        pane.rect.y
            + pane.header
            + crate::theme::PANE_PAD
            + rows as f32 * app.pane_cell(terminal).1,
    )
}

/// Where the companion stands to ask for `session`: in the empty rows under the last text of its pane. None when
/// that pane is not on screen, is a chat, is scrolled back or has no room, and the companion keeps its corner.
pub(super) fn stand(app: &App, session: u64) -> Option<(f32, f32)> {
    if !crate::view::pip_walks(app.layout) || app.chat.shown(dawsha_core::ids::SessionId(session)) {
        return None;
    }
    let pane = shown(app).into_iter().find(|pane| {
        app.panes
            .get(pane.index)
            .is_some_and(|p| p.snapshot.session.0 == session && p.offset == 0)
    })?;
    let from = text_end(app, &pane)?;
    let free = pane.rect.y + pane.rect.height - pane.foot - from;
    let size = app.settings.pip.size.pixels();
    let two = super::pip_seat::beside(app, size);
    let countdown = if app.settings.pip.focus_until > 0 {
        crate::view::FOCUS_CHIP.1
    } else {
        0.0
    };
    if free < size + countdown + UNDER_TEXT {
        return None;
    }
    walk_spot(
        (pane.rect.x + two, from, pane.rect.width - two, free),
        (app.window.width, app.window.height),
        size,
    )
}

/// What a card over the panes must leave in sight.
fn kept_clear(app: &App) -> Vec<Rectangle> {
    let asking = app
        .pip_life
        .need_since
        .iter()
        .min_by_key(|(_, (since, _))| *since)
        .map(|(session, _)| *session);
    let mut clear = Vec::new();
    for pane in shown(app) {
        let Some(terminal) = app.panes.get(pane.index) else {
            continue;
        };
        let rect = pane.rect;
        let band = |y: f32, height: f32| Rectangle { y, height, ..rect };
        let bottom = rect.y + rect.height;
        clear.push(band(rect.y, pane.header));
        if pane.foot > 0.0 {
            clear.push(band(bottom - pane.foot, pane.foot));
        }
        if app.chat.shown(terminal.snapshot.session) {
            clear.push(band(bottom - pane.foot - BOX, BOX));
        } else if Some(terminal.snapshot.session.0) == asking {
            if let Some(end) = text_end(app, &pane) {
                clear.push(band(rect.y, end - rect.y));
            }
        }
    }
    clear
}

/// The height a note's card takes, a little generously.
fn card_height(note: &Note) -> f32 {
    let rows: usize = note
        .lines
        .iter()
        .map(|line| line.chars().count().div_ceil(CARD_LINE).max(1))
        .sum::<usize>()
        + usize::from(note.title.is_some());
    let buttons = if note.actions.is_empty() { 0.0 } else { 38.0 };
    let sessions = note.sessions.len() as f32 * 30.0;
    rows as f32 * 20.0 + sessions + buttons + 28.0
}

/// Where a note's card goes over the panes: beside the companion where nothing it must keep clear is, else as near
/// the companion's resting corner as such a place exists. None outside the layouts with panes.
pub(crate) fn card_spot(app: &App, width: f32) -> Option<Rectangle> {
    let note = app.pip_life.note.as_ref()?;
    if !matches!(app.layout, Layout::Grid | Layout::Focus) {
        return None;
    }
    let height = card_height(note);
    let clear = kept_clear(app);
    let size = app.settings.pip.size.pixels();
    let two = super::pip_seat::beside(app, size);
    let countdown = if app.settings.pip.focus_until > 0 {
        crate::view::FOCUS_CHIP.1
    } else {
        0.0
    };
    let card = |x: f32, y: f32| Rectangle {
        x,
        y,
        width,
        height,
    };
    let room = app.window;
    let fits = |spot: &Rectangle, pet: (f32, f32)| {
        let pet = Rectangle {
            x: pet.0 - two,
            y: pet.1 - countdown,
            width: two + size,
            height: size + countdown,
        };
        spot.x >= GAP
            && spot.y >= app.top_height()
            && spot.x + width <= room.width - GAP
            && spot.y + height <= room.height - GAP
            && spot.intersection(&pet).is_none()
            && clear.iter().all(|kept| spot.intersection(kept).is_none())
    };
    let pet = super::pip_ui::place(app, std::time::Instant::now());
    let right = (pet.0 + size - width).clamp(GAP, (room.width - width - GAP).max(GAP));
    let above = card(right, pet.1 - countdown - GAP - height);
    let under = card(right, pet.1 + size + GAP);
    let level = pet.1 + size - height;
    let mut near = [
        above,
        under,
        card(pet.0 - GAP - width, level),
        card(pet.0 + size + GAP, level),
    ];
    if pet.1 < room.height / 2.0 {
        near.swap(0, 1);
    }
    if let Some(spot) = near.into_iter().find(|spot| fits(spot, pet)) {
        return Some(spot);
    }
    let corner = super::pip_life::corner(app);
    let home = (
        (corner.0 + size - width).max(GAP),
        corner.1 - countdown - GAP - height,
    );
    let across = std::iter::once(home.0).chain(clear.iter().map(|kept| kept.x - width - GAP));
    let down: Vec<f32> = [home.1, corner.1 + size - height]
        .into_iter()
        .chain(clear.iter().map(|kept| kept.y - height - 1.0))
        .collect();
    let far = |spot: &Rectangle| (spot.x - home.0).hypot(spot.y - home.1);
    across
        .flat_map(|x| down.iter().map(move |&y| card(x, y)))
        .filter(|spot| fits(spot, pet))
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .or(Some(card(home.0, home.1.max(app.top_height()))))
}
