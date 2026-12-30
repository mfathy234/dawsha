//! The building with everybody in it, and who of them is before the person or under the mouse.

use super::blocks::Blocks;
use super::building::{shell, Made, Plan, Shell};
use super::camera::Camera;
use super::cat::Cat;
use super::crew::Crew;
use super::darts::Darts;
use super::facts::Who;
use super::figure::pose::Act;
use super::keep;
use super::labels::{self, Label, Lens};
use super::looks::style;
use super::math::V3;
use super::office::BELL;
use super::planners::{Does, Figure, Planners};
use super::planning;
use super::slate;
use super::staff::{Guest, Staff};
use super::stage::View;
use super::weapon::Weapon;
use iced::Point;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// How near a click has to be to somebody.
const REACH: f32 = 34.0;
const SMALL: f32 = 16.0;
/// How near somebody has to stand, inside, and how straight before the person: to talk to them, over their desk and
/// the rug before it, and to hit them.
const TALK: (f32, f32) = (92.0, 0.72);
const HIT: (f32, f32) = (58.0, 0.72);
/// Mar3y is small and quick, so it counts from farther away, more to the side, and a click near it is enough.
const CAT_TALK: f32 = 84.0;
const CAT_BEFORE: f32 = 0.45;
const CAT_REACH: f32 = 60.0;
/// The bell counts from the other side of the desk.
const RING: (f32, f32) = (62.0, 0.4);
const BELL_REACH: f32 = 30.0;
/// A board counts from across its room, and after anybody who stands as near.
const READS: (f32, f32) = (62.0, 0.5);
const BEHIND: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Near {
    Worker(Who),
    Cat,
    /// The bell on the person's own desk.
    Bell,
    /// The board of a planning room: before it the mouse is the person's, for the panel beside the picture.
    Board,
    /// The board in the person's own office, which turns to its next page.
    Slate,
}

pub struct World {
    pub hash: u64,
    pub plan: Plan,
    pub shell: Shell,
    pub still: Arc<Blocks>,
    pub crew: Crew,
    /// The people of the white office.
    pub staff: Staff,
    pub cat: Cat,
    pub camera: Camera,
    pub weapon: Weapon,
    pub darts: Darts,
    pub time: f32,
    /// Who is in the planning rooms.
    pub planners: Planners,
    /// The runs that have a planning room, in the order of their rooms.
    runs: Vec<u64>,
}

/// The runs of the planning rooms of this view.
fn runs(view: &View) -> Vec<u64> {
    view.plans.iter().map(|board| board.key).collect()
}

/// Changes when the walls have to be built again.
fn building_hash(view: &View) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    view.day.hash(&mut hasher);
    view.decor.hash(&mut hasher);
    view.scenery.hash(&mut hasher);
    for room in &view.rooms {
        room.color.hash(&mut hasher);
        room.name.hash(&mut hasher);
        room.sign.hash(&mut hasher);
    }
    view.rooms.len().hash(&mut hasher);
    for board in &view.plans {
        board.key.hash(&mut hasher);
    }
    hasher.finish()
}

/// How somebody of a planning room holds itself as a person of the white office.
fn guest(one: &Figure) -> Guest {
    let (act, reach) = match one.does {
        _ if one.walks => (Act::Walk, 0.0),
        Does::Points => (Act::Point, 0.0),
        Does::Stands => (Act::Stand, 0.0),
        Does::Types => (Act::Bench, 0.0),
        Does::Talks => (Act::Talk, 0.0),
        Does::Asks => (Act::Ask, 0.0),
        Does::Reaches(high) => (Act::Reach, high),
    };
    Guest {
        who: one.who,
        kind: one.kind,
        helper: !one.lead,
        act,
        at: (one.x, one.z),
        reach,
    }
}

/// What the building of this view is made of.
fn made(view: &View) -> Made<'static> {
    Made {
        style: style(view.decor),
        round: view.scenery,
        day: view.day,
    }
}

impl World {
    pub fn new(view: &View) -> Self {
        let look = style(view.decor);
        let plan = Plan::with_boards(view.rooms.len(), view.plans.len(), look);
        let shell = shell(&plan, &view.rooms, &made(view));
        Self {
            planners: Planners::default(),
            runs: runs(view),
            hash: building_hash(view),
            still: Arc::new(shell.solid.clone()),
            crew: Crew::of(style(view.decor).people()),
            staff: Staff::default(),
            cat: Cat::new(&plan),
            camera: Camera::new(&plan).opened(&plan, view.scenery != super::Scenery::None),
            weapon: Weapon::default(),
            darts: Darts::default(),
            time: 0.0,
            shell,
            plan,
        }
    }

    /// Lets the people of the white office follow the crew by `dt`. In another look nobody is kept.
    pub fn cast(&mut self, view: &View, dt: f32) {
        if !self.crew.tall {
            self.staff.clear();
            return;
        }
        let dt = if view.still { 0.0 } else { dt };
        let guests: Vec<Guest> = view
            .plans
            .iter()
            .flat_map(|board| self.planners.people(board))
            .map(|one| guest(&one))
            .collect();
        self.staff.follow(
            &view.rooms,
            &self.plan,
            (&self.crew, &guests),
            (self.time, dt),
            view.still,
        );
    }

    pub fn rebuild(&mut self, view: &View) {
        let hash = building_hash(view);
        if hash == self.hash {
            return;
        }
        self.crew.tall = style(view.decor).people();
        let plan = Plan::with_boards(view.rooms.len(), view.plans.len(), style(view.decor));
        self.shell = shell(&plan, &view.rooms, &made(view));
        self.still = Arc::new(self.shell.solid.clone());
        self.hash = hash;
        self.darts.clear();
        // The person stays in the room they stand in, also when it moves; never back to the door.
        let runs = runs(view);
        let stood = (self.camera.x, self.camera.z);
        let stays = keep::place((&self.plan, &self.runs), (&plan, &runs), stood);
        self.camera.carry(stays.unwrap_or(stood));
        self.runs = runs;
        if plan.spots != self.plan.spots {
            self.camera.rebuilt(&plan);
            self.cat = Cat::new(&plan);
            self.crew.rebuilt();
        } else if !plan.is_free(self.camera.x, self.camera.z) {
            // Another look left no place near where the person stands.
            self.camera.rebuilt(&plan);
        }
        self.camera
            .look_round(&plan, view.scenery != super::Scenery::None);
        self.plan = plan;
    }

    /// Whether the person stands in a planning room: there they hold no toy.
    pub fn plans(&self) -> bool {
        let (x, z) = (self.camera.x, self.camera.z);
        self.camera.inside > 0.5 && self.plan.board_at(x, z).is_some()
    }

    /// How far a place is from the person, when it is within `reach` and straight enough before them.
    fn before(&self, (x, z): (f32, f32), (reach, straight): (f32, f32)) -> Option<f32> {
        let (s, c) = self.camera.heading.sin_cos();
        let (dx, dz) = (x - self.camera.x, z - self.camera.z);
        let far = dx.hypot(dz).max(0.1);
        (far < reach && (dx * s + dz * c) / far > straight).then_some(far)
    }

    /// The nearest one before the person: a worker, or one of its helpers.
    fn reached(&self, view: &View, within: (f32, f32)) -> Option<(f32, Who)> {
        let all = self.crew.everybody(&view.rooms, &self.plan);
        let near = |(who, [x, _, z]): (Who, V3)| Some((self.before((x, z), within)?, who));
        all.into_iter()
            .filter_map(near)
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The toy lands on the nearest one before the person, if somebody is in reach. Never on Mar3y.
    /// The pistol sends off a dart instead.
    pub fn land(&mut self, view: &View) {
        if self.weapon.shoots() {
            let shell = &self.shell;
            let walls = [
                &shell.solid,
                &shell.glass,
                &shell.left,
                &shell.right,
                &shell.front,
                &shell.roof_glass,
            ];
            let people = self.crew.everybody(&view.rooms, &self.plan);
            self.darts.fire(&self.camera, &walls, &people);
            return;
        }
        if let Some((_, who)) = self.reached(view, HIT) {
            self.crew.take_hit(who);
        }
    }

    /// Whoever stands before the person, inside.
    pub fn near(&self, view: &View) -> Option<Near> {
        let worker = self
            .reached(view, TALK)
            .map(|(far, who)| (far, Near::Worker(who)));
        let cat = self.before((self.cat.x, self.cat.z), (CAT_TALK, CAT_BEFORE));
        let cat = cat.map(|far| (far, Near::Cat));
        let bell = self.before(BELL, RING).map(|far| (far, Near::Bell));
        let boards = self.plan.spots.iter().filter(|spot| spot.board.is_some());
        let board = boards
            .filter_map(|spot| self.before(planning::middle(spot.x, spot.z), READS))
            .map(|far| (far + BEHIND, Near::Board))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let slate = self.before(slate::MIDDLE, slate::NEAR);
        let slate = slate.map(|far| (far + BEHIND, Near::Slate));
        worker
            .into_iter()
            .chain(cat)
            .chain(bell)
            .chain(board)
            .chain(slate)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, near)| near)
    }

    pub fn hint(&self, view: &View, near: Near, lens: &Lens<'_>) -> Option<Label> {
        match near {
            Near::Cat => {
                let at = [self.cat.x, 26.0, self.cat.z];
                labels::hint(lens, "Pet Mar3y", at)
            }
            Near::Bell => labels::hint(lens, "Call everyone", [BELL.0, 24.0, BELL.1]),
            Near::Slate => {
                labels::hint(lens, "Next page", [slate::MIDDLE.0, 12.0, slate::MIDDLE.1])
            }
            Near::Board => {
                let boards = self.plan.spots.iter().filter(|spot| spot.board.is_some());
                let (x, z) = boards
                    .map(|spot| planning::middle(spot.x, spot.z))
                    .find(|at| self.before(*at, READS).is_some())?;
                labels::hint(lens, "Use the mouse", [x, 6.0, z])
            }
            Near::Worker(who) => {
                let all = self.crew.everybody(&view.rooms, &self.plan);
                let (_, [x, _, z]) = all.into_iter().find(|(one, _)| *one == who)?;
                let mut workers = view.rooms.iter().flat_map(|room| &room.desks);
                let worker = workers.find(|worker| worker.id == who.session)?;
                let seated = self.crew.men.get(&who.session).is_some_and(|m| m.seated);
                let (name, high) = match who.helper {
                    Some(key) => (&worker.helpers.iter().find(|h| h.key == key)?.name, 20.0),
                    None => (&worker.name, if seated { 36.0 } else { 27.0 }),
                };
                // People are taller than the little figures, but sit lower than they do.
                let high = match (self.crew.tall, seated && who.helper.is_none()) {
                    (true, true) => 27.0,
                    (true, false) => 33.0,
                    (false, _) => high,
                };
                labels::hint(lens, &format!("Look at {name}"), [x, high, z])
            }
        }
    }

    /// Who is under a click.
    pub fn under(&self, view: &View, lens: &Lens<'_>, at: Point) -> Option<Near> {
        let all = self.crew.everybody(&view.rooms, &self.plan);
        let workers = all.into_iter().map(|(who, place)| {
            let least = if who.helper.is_some() { SMALL } else { REACH };
            (Near::Worker(who), place, least)
        });
        let cat = (Near::Cat, [self.cat.x, 8.0, self.cat.z], CAT_REACH);
        let bell = (Near::Bell, [BELL.0 - 3.4, 14.0, BELL.1], BELL_REACH);
        // The nearer the eyes, the larger they are and so is what counts as on them.
        let far = |[x, y, z]: V3, least: f32| {
            let middle = lens.place([x, y, z])?;
            let edge = lens.place([x, y + 12.0, z]);
            let reach = edge.map_or(least, |edge| middle.distance(edge).max(least));
            Some(middle.distance(at) / reach)
        };
        let on = workers
            .chain([cat, bell])
            .filter_map(|(who, place, least)| Some((far(place, least)?, who)))
            .filter(|(far, _)| *far < 1.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, who)| who);
        // The board of the office is behind everybody: it counts where nobody else is under the click.
        on.or_else(|| slate::holds(lens, at).then_some(Near::Slate))
    }
}
