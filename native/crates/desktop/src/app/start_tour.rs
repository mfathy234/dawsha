//! The guided tour: eight steps, each pointing at something on screen. A step whose target is not
//! there is skipped.

use super::start_flow::StartMsg;
use super::{App, Msg};
use crate::page_bar::Page;
use crate::ui::spotlight;
use iced::keyboard::{key::Named, Key};
use iced::{Rectangle, Task};
use std::collections::HashMap;

/// The guided tour in order: the target's id, the title and the text.
pub const STEPS: [(&str, &str, &str); 8] = [
    (
        "tour-new-session",
        "Start a session",
        "Start Claude, Codex or a shell in your project.",
    ),
    (
        "tour-pane",
        "Your sessions",
        "Each agent runs in its own pane. Keep sessions side by side as you work.",
    ),
    (
        "tour-chat-switch",
        "Read as chat",
        "Switch a session between its terminal and a readable chat.",
    ),
    (
        "tour-chat-input",
        "Message your agent",
        "Use / for commands, @ for files, and Up to revisit earlier messages.",
    ),
    (
        "tour-nav-Files",
        "Review changed files",
        "Browse, review and edit project files in Files.",
    ),
    (
        "tour-usage",
        "Session usage",
        "See the model, context and cost under each agent session.",
    ),
    (
        "tour-notifications",
        "See what needs you",
        "Notifications keep messages and sessions that need attention together.",
    ),
    (
        "tour-nav-Work",
        "Review your work",
        "Work shows what got done. Usage breaks down the cost.",
    ),
];

#[derive(Debug, Default)]
pub struct Tour {
    pub step: usize,
    /// Where each target on screen is.
    pub found: HashMap<&'static str, Rectangle>,
}

impl Tour {
    /// The place of the current step's target, once it was found.
    pub fn target(&self) -> Option<Rectangle> {
        self.found.get(STEPS.get(self.step)?.0).copied()
    }

    fn shown(&self, step: usize) -> bool {
        STEPS
            .get(step)
            .is_some_and(|(id, ..)| self.found.contains_key(id))
    }

    pub fn next(&self) -> Option<usize> {
        (self.step + 1..STEPS.len()).find(|step| self.shown(*step))
    }

    pub fn previous(&self) -> Option<usize> {
        (0..self.step).rev().find(|step| self.shown(*step))
    }
}

#[derive(Debug, Clone)]
pub enum TourMsg {
    Start,
    Found(HashMap<&'static str, Rectangle>),
    Next,
    Back,
    Close,
}

/// Reads where the targets are now.
pub(super) fn find() -> Task<Msg> {
    spotlight::find(STEPS.iter().map(|(id, ..)| *id).collect())
        .map(|found| Msg::StartUi(StartMsg::Tour(TourMsg::Found(found))))
}

pub(super) fn update(app: &mut App, message: TourMsg) -> Task<Msg> {
    match message {
        TourMsg::Start => {
            app.show_more = false;
            app.start.tour = Some(Tour::default());
            return find();
        }
        TourMsg::Found(mut found) => {
            // A hidden page that is open stands in the bar, but the tour does not point at it.
            for (id, page) in [
                ("tour-nav-Files", Page::Files),
                ("tour-nav-Work", Page::Work),
            ] {
                if app.settings.pages.is_hidden(page) {
                    found.remove(id);
                }
            }
            if let Some(tour) = app.start.tour.as_mut() {
                tour.found = found;
                if !tour.shown(tour.step) {
                    match tour.next() {
                        Some(step) => tour.step = step,
                        None => app.start.tour = None,
                    }
                }
            }
        }
        TourMsg::Next => {
            if let Some(tour) = app.start.tour.as_mut() {
                match tour.next() {
                    Some(step) => tour.step = step,
                    None => app.start.tour = None,
                }
                return find();
            }
        }
        TourMsg::Back => {
            if let Some(tour) = app.start.tour.as_mut() {
                if let Some(step) = tour.previous() {
                    tour.step = step;
                }
                return find();
            }
        }
        TourMsg::Close => app.start.tour = None,
    }
    Task::none()
}

pub(super) fn key(app: &mut App, key: &Key) -> Task<Msg> {
    match key {
        Key::Named(Named::ArrowRight | Named::Enter) => update(app, TourMsg::Next),
        Key::Named(Named::ArrowLeft) => update(app, TourMsg::Back),
        _ => Task::none(),
    }
}
