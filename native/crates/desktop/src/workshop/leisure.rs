//! What the people of the white office do when their sessions have nothing to do: two talk at the cart by turns, and
//! one who rested long looks out of the window.

use super::building::Plan;
use std::f32::consts::PI;
use std::time::Duration;

/// The order in which people take the places at the cart: the first two side by side, so that they can talk.
pub const SIDE_BY_SIDE: [usize; 6] = [0, 2, 1, 3, 4, 5];
/// How long somebody stretches at the desk when the work is done.
pub const STRETCH: f32 = 3.4;
/// How long two talk before they only stand together, so that the picture can rest, and how long one of them has the
/// word.
pub const CHATS: f32 = 45.0;
const TURN: f32 = 4.2;
/// After this long with nothing to do, one who has nobody to talk to goes to look out of the window.
pub const GAZES: Duration = Duration::from_secs(40);
/// How far down the corridor one stands at its glass.
const WINDOW: f32 = 80.5;

/// A talk with whoever stands beside it at the cart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chat {
    /// Seconds since the two came together.
    pub since: f32,
    /// On which side the other one stands: 1 is to the right.
    pub side: f32,
    /// Whether it has the word first.
    pub first: bool,
}

/// The place at the cart beside this one, close enough to talk.
pub fn beside(at: usize) -> Option<usize> {
    match at {
        0 => Some(2),
        2 => Some(0),
        1 => Some(3),
        3 => Some(1),
        _ => None,
    }
}

/// How much one of two who talk says now: each has the word for a while, and after a time both only stand there.
pub fn said(chat: Chat) -> f32 {
    let turn = (chat.since / TURN) as usize;
    let mine = (turn % 2 == 0) == chat.first;
    if !mine || chat.since >= CHATS {
        return 0.0;
    }
    let part = (chat.since % TURN) / TURN;
    ((part * PI).sin() * 3.0).min(1.0)
}

/// Where one stands to look out: before the glass of the corridor, clear of the cart, of those at it and of the
/// doors.
pub fn window(plan: &Plan) -> (f32, f32) {
    let right = plan.cart + 124.0;
    let x = if right < plan.width - 12.0 {
        right
    } else {
        plan.cart - 66.0
    };
    (x.clamp(8.0, plan.width - 8.0), WINDOW)
}
