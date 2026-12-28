//! The amounts other pages show: what the next release cost so far, and what was used while the person was away.

use super::cost::{send, CostMsg, CostTab};
use super::usage::{projects, service};
use crate::app::{App, Layout, Msg};
use crate::cost_page;
use crate::services::now_millis;
use dawsha_usage::ledger::Amount;
use iced::Task;

/// The span the away card tells of.
type Span = (i64, i64);

#[derive(Default)]
pub struct Links {
    release: Option<(String, Option<f64>)>,
    away: Option<(Span, Option<f64>)>,
}

/// What the next release of the project in `folder` cost so far; None until it is read or when nothing has a price.
pub fn release(app: &App, folder: &str) -> Option<f64> {
    let (read, cost) = app.pages.usage.cost.links.release.as_ref()?;
    cost.filter(|_| read == folder)
}

/// What was used between leaving and coming back.
pub fn away(app: &App, from: i64, until: i64) -> Option<f64> {
    let (span, cost) = app.pages.usage.cost.links.away.as_ref()?;
    cost.filter(|_| *span == (from, until))
}

/// Opens the Usage page on the releases of the project in `folder`.
pub(super) fn open_release(app: &mut App, folder: &str) -> Task<Msg> {
    let found = projects(app).into_iter().find(|p| p.folder == folder);
    let state = &mut app.pages.usage.cost;
    state.tab = CostTab::Releases;
    state.project = found.map(|project| project.id);
    state.releases = None;
    state.release = 0;
    let read = super::cost::read_releases(app);
    Task::batch([crate::app::update(app, Msg::SetLayout(Layout::Usage)), read])
}

/// Reads the next release's cost, off the window's thread.
pub(in crate::app) fn read_release(app: &mut App, folder: &str) -> Task<Msg> {
    let known = projects(app);
    let Some(id) = known
        .iter()
        .find(|p| p.folder == folder)
        .map(|p| p.id.clone())
    else {
        return Task::none();
    };
    let Some((service, homes)) = service(app) else {
        return Task::none();
    };
    let folder = folder.to_owned();
    let now = now_millis();
    crate::work::perform(
        async move {
            // The first is what was used since the newest tag. A folder git cannot read has no amount to show.
            let read = cost_page::project_releases(&service, &homes, &known, &id, now);
            read.ok()?.first()?.total.cost()
        },
        move |cost| send(CostMsg::ReleaseCost(folder.clone(), cost)),
    )
}

/// Reads what the shown away card cost, once for each card.
pub(super) fn read_away(app: &mut App) -> Task<Msg> {
    let Some(span) = app.settings.away_card.as_ref().map(|c| (c.from, c.until)) else {
        return Task::none();
    };
    let links = &app.pages.usage.cost.links;
    if links.away.as_ref().is_some_and(|(read, _)| *read == span) {
        return Task::none();
    }
    let Some((service, homes)) = service(app) else {
        return Task::none();
    };
    app.pages.usage.cost.links.away = Some((span, None));
    crate::work::perform(
        async move {
            let files = service.lock().ok()?.files(&homes, span.0);
            let mut sum = Amount::default();
            files
                .iter()
                .flat_map(|file| file.charges.iter())
                .filter(|charge| (span.0..=span.1).contains(&charge.at))
                .for_each(|charge| sum.add(charge));
            sum.cost()
        },
        move |cost| send(CostMsg::AwayCost(span, cost)),
    )
}

impl Links {
    pub(super) fn released(&mut self, folder: String, cost: Option<f64>) {
        self.release = Some((folder, cost));
    }

    pub(super) fn came_back(&mut self, span: Span, cost: Option<f64>) {
        if self.away.as_ref().is_some_and(|(asked, _)| *asked == span) {
            self.away = Some((span, cost));
        }
    }
}
