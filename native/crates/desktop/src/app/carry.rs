//! What the pointer carries: a pane by its header, a tab, or a project row. The blocks under it
//! report when it is over them; a release anywhere else does nothing.

use super::{App, Msg};
use dawsha_core::ids::SessionId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thing {
    /// A grid pane, by any of its sessions.
    Pane(u64),
    Tab(u64),
    Project(String),
}

impl Thing {
    fn same_kind(&self, other: &Thing) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

#[derive(Debug, Default)]
pub struct CarryState {
    pub held: Option<Thing>,
    /// What the pointer is over, one of each kind.
    over: Vec<Thing>,
}

impl CarryState {
    /// The place a release would drop on: of the carried kind, and not the thing itself.
    pub fn landing(&self) -> Option<&Thing> {
        let held = self.held.as_ref()?;
        self.over.iter().find(|t| t.same_kind(held) && *t != held)
    }
}

#[derive(Debug, Clone)]
pub enum CarryMsg {
    Start(Thing),
    Over(Thing, bool),
    Drop,
}

/// Whether the project `id` may take the place of `target`: both pinned or both not.
pub fn may_drop(app: &App, id: &str, target: &str) -> bool {
    let projects = super::sidebar::projects(app);
    let pinned = |id: &str| projects.iter().find(|p| p.id == id).map(|p| p.pinned);
    id != target && pinned(id).is_some() && pinned(id) == pinned(target)
}

fn drop_held(app: &mut App) {
    let landing = app.carry.landing().cloned();
    let held = app.carry.held.take();
    match (held, landing) {
        (Some(Thing::Pane(from)), Some(Thing::Pane(onto))) => {
            let Some(i) = super::position(app, SessionId(onto)) else {
                return;
            };
            let place = super::tabs::number(app, i) - 1;
            super::tabs::move_pane(app, SessionId(from), place);
        }
        (Some(Thing::Tab(from)), Some(Thing::Tab(onto))) => {
            super::tabs::move_tab(app, SessionId(from), SessionId(onto));
        }
        (Some(Thing::Project(id)), Some(Thing::Project(target))) => {
            if may_drop(app, &id, &target) {
                super::sidebar_actions::reorder(app, &id, &target);
            }
        }
        _ => {}
    }
}

pub(super) fn update(app: &mut App, message: CarryMsg) -> iced::Task<Msg> {
    match message {
        CarryMsg::Start(thing) => {
            // A maximised or single pane has nowhere to go.
            let still = matches!(thing, Thing::Pane(_)) && app.layout != super::Layout::Grid;
            if !still {
                app.carry.held = Some(thing);
            }
        }
        CarryMsg::Over(thing, over) => {
            if over {
                app.carry.over.retain(|t| !t.same_kind(&thing));
                app.carry.over.push(thing);
            } else {
                app.carry.over.retain(|t| *t != thing);
            }
        }
        CarryMsg::Drop => drop_held(app),
    }
    iced::Task::none()
}
