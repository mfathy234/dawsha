//! The widget that shows the workshop, turns it, and lets the person walk inside.

use super::blocks::Blocks;
use super::building::{shell, Made, Plan, Shell};
use super::camera::{Camera, Keys, Sight};
use super::cat::Cat;
use super::crew::Crew;
use super::facts::{Room, Who};
use super::gpu::{Frame, Picture};
use super::labels::{self, Label, Lens};
use super::looks::style;
use super::math::V3;
use super::picture::Moment;
use super::weapon::Weapon;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{mouse, renderer, Clipboard, Renderer as _, Shell as Sent, Widget};
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{self, Key};
use iced::widget::shader::{self, Shader};
use iced::window::{self, RedrawRequest};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The time between two pictures: while the person moves, while somebody works, and while another program has the
/// keyboard.
const SMOOTH: Duration = Duration::from_millis(8);
const CALM: Duration = Duration::from_millis(33);
const AWAY: Duration = Duration::from_millis(125);
/// A press that moves less than this is a click.
const DRAG: f32 = 6.0;
/// How near a click has to be to somebody.
const REACH: f32 = 34.0;
const SMALL: f32 = 16.0;
/// How near somebody has to stand, inside, and how straight before the person: to talk to them, over their desk and
/// the rug before it, and to hit them.
const TALK: (f32, f32) = (92.0, 0.72);
/// How long, in seconds.
const LINGERS: f32 = 0.2;
const HIT: (f32, f32) = (58.0, 0.72);
/// Mar3y is small and quick, so it counts from farther away, more to the side, and a click near it is enough.
const CAT_TALK: f32 = 84.0;
const CAT_BEFORE: f32 = 0.45;
const CAT_REACH: f32 = 60.0;

/// What the person did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageMsg {
    /// Chose a worker, or nobody.
    Pick(Option<Who>),
    /// Left the walk.
    Leave,
    /// Somebody else stands before the person now, or nobody.
    Near(Option<Who>),
}

/// What to show.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub rooms: Vec<Room>,
    pub day: bool,
    pub decor: super::Decor,
    pub scenery: super::Scenery,
    pub still: bool,
    pub picked: Option<Who>,
    pub walking: bool,
    /// How wide the card at the right is, 0 without one.
    pub card: f32,
    /// Whether the keys are the walk's: not while a dialog is open.
    pub keys: bool,
    /// Goes up each time the person asks for the first view again.
    pub resets: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Near {
    Worker(Who),
    Cat,
}

struct Drag {
    from: Point,
    last: Point,
    /// How far the pointer went since the press, there and back counted both.
    far: f32,
}

impl Drag {
    /// Whether it is a look around and no click.
    fn on(&self) -> bool {
        self.far > DRAG
    }
}

struct World {
    hash: u64,
    plan: Plan,
    shell: Shell,
    still: Arc<Blocks>,
    crew: Crew,
    cat: Cat,
    camera: Camera,
    weapon: Weapon,
    time: f32,
}

#[derive(Default)]
struct State {
    world: Option<World>,
    last: Option<Instant>,
    frame: Option<Arc<Frame>>,
    labels: Vec<Label>,
    stamp: u64,
    keys: Keys,
    drag: Option<Drag>,
    /// Nothing moved in the last picture.
    rested: bool,
    /// Who stands before the person this moment, and for how long.
    before: Option<Near>,
    since: f32,
    near: Option<Near>,
    /// What the page was told of it.
    told: Option<Who>,
    played: bool,
    picked: Option<Who>,
    /// Where the chosen one stood when the camera last turned to them.
    aimed: Option<(f32, f32)>,
    walking: bool,
    resets: u32,
    away: bool,
    drawn: Option<(View, Size)>,
}

impl Drop for State {
    fn drop(&mut self) {
        // The page may be left in the middle of a look around.
        if self.drag.is_some() {
            iced_winit::hold_pointer(false);
        }
    }
}

pub struct Stage<'a, M> {
    view: View,
    on: Box<dyn Fn(StageMsg) -> M + 'a>,
}

/// The workshop, filling its place.
pub fn stage<'a, M: 'a>(view: View, on: impl Fn(StageMsg) -> M + 'a) -> Element<'a, M> {
    Element::new(Stage {
        view,
        on: Box::new(on),
    })
}

/// Changes when the walls have to be built again.
fn building_hash(view: &View) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    view.day.hash(&mut hasher);
    view.decor.hash(&mut hasher);
    view.scenery.hash(&mut hasher);
    for room in &view.rooms {
        room.color.hash(&mut hasher);
    }
    view.rooms.len().hash(&mut hasher);
    hasher.finish()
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
    fn new(view: &View) -> Self {
        let plan = Plan::styled(view.rooms.len(), style(view.decor));
        let shell = shell(&plan, &view.rooms, &made(view));
        Self {
            hash: building_hash(view),
            still: Arc::new(shell.solid.clone()),
            crew: Crew::default(),
            cat: Cat::new(&plan),
            camera: Camera::new(&plan).opened(&plan, view.scenery != super::Scenery::None),
            weapon: Weapon::default(),
            time: 0.0,
            shell,
            plan,
        }
    }

    fn rebuild(&mut self, view: &View) {
        let hash = building_hash(view);
        if hash == self.hash {
            return;
        }
        let plan = Plan::styled(view.rooms.len(), style(view.decor));
        self.shell = shell(&plan, &view.rooms, &made(view));
        self.still = Arc::new(self.shell.solid.clone());
        self.hash = hash;
        if plan.spots != self.plan.spots {
            self.camera.rebuilt(&plan);
            self.cat = Cat::new(&plan);
            self.crew.rebuilt();
        } else if !plan.is_free(self.camera.x, self.camera.z) {
            // Another look put something where the person stands.
            self.camera.rebuilt(&plan);
        }
        self.camera
            .look_round(&plan, view.scenery != super::Scenery::None);
        self.plan = plan;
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
    fn land(&mut self, view: &View) {
        if let Some((_, who)) = self.reached(view, HIT) {
            self.crew.take_hit(who);
        }
    }

    /// Whoever stands before the person, inside.
    fn near(&self, view: &View) -> Option<Near> {
        let worker = self
            .reached(view, TALK)
            .map(|(far, who)| (far, Near::Worker(who)));
        let cat = self.before((self.cat.x, self.cat.z), (CAT_TALK, CAT_BEFORE));
        let cat = cat.map(|far| (far, Near::Cat));
        worker
            .into_iter()
            .chain(cat)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, near)| near)
    }

    fn hint(&self, view: &View, near: Near, lens: &Lens<'_>) -> Option<Label> {
        match near {
            Near::Cat => {
                let at = [self.cat.x, 26.0, self.cat.z];
                labels::hint(lens, "Pet Mar3y", at)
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
                labels::hint(lens, &format!("Look at {name}"), [x, high, z])
            }
        }
    }

    /// Who is under a click.
    fn under(&self, view: &View, lens: &Lens<'_>, at: Point) -> Option<Near> {
        let all = self.crew.everybody(&view.rooms, &self.plan);
        let workers = all.into_iter().map(|(who, place)| {
            let least = if who.helper.is_some() { SMALL } else { REACH };
            (Near::Worker(who), place, least)
        });
        let cat = (Near::Cat, [self.cat.x, 8.0, self.cat.z], CAT_REACH);
        // The nearer the eyes, the larger they are and so is what counts as on them.
        let far = |[x, y, z]: V3, least: f32| {
            let middle = lens.place([x, y, z])?;
            let edge = lens.place([x, y + 12.0, z]);
            let reach = edge.map_or(least, |edge| middle.distance(edge).max(least));
            Some(middle.distance(at) / reach)
        };
        workers
            .chain([cat])
            .filter_map(|(who, place, least)| Some((far(place, least)?, who)))
            .filter(|(far, _)| *far < 1.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, who)| who)
    }
}

impl State {
    fn lens<'a>(&self, world: &World, sight: &'a Sight, bounds: Rectangle) -> Lens<'a> {
        Lens {
            sight,
            bounds,
            inside: (world.camera.inside > 0.5).then_some((world.camera.x, world.camera.z)),
        }
    }

    /// Takes over what changed since the last picture.
    fn follow(&mut self, view: &View, size: Size) {
        let world = self.world.get_or_insert_with(|| World::new(view));
        world.rebuild(view);
        world
            .crew
            .follow(&view.rooms, &world.plan, view.still, Instant::now());
        if view.resets != self.resets {
            self.resets = view.resets;
            world.camera.go_home();
        }
        if view.walking != self.walking {
            self.walking = view.walking;
            self.keys = Keys::default();
            self.drag = None;
            iced_winit::hold_pointer(false);
            if view.walking {
                world.camera.enter(&world.plan);
            }
        }
        if !view.keys {
            self.keys = Keys::default();
        }
        let place = view.picked.and_then(|who| world.crew.men.get(&who.session));
        let place = place.map(|man| (man.x, man.z));
        // They may walk to their desk while the person talks to them.
        let left = |(x, z): (f32, f32), (ax, az): (f32, f32)| (x - ax).hypot(z - az) > 14.0;
        let gone = place.zip(self.aimed).is_some_and(|(at, was)| left(at, was));
        if view.picked != self.picked || gone {
            (self.picked, self.aimed) = (view.picked, place);
            let aspect = size.width / size.height.max(1.0);
            let covered = (view.card / size.width.max(1.0)).min(0.75);
            world.camera.make_room(covered, aspect);
            if !view.walking {
                let plan = &world.plan;
                world.camera.look_at(place, plan, covered, aspect);
            }
        }
    }

    /// Moves everything on to `now` and makes the picture. Says when the next one is wanted.
    fn advance(&mut self, view: &View, bounds: Rectangle, now: Instant) -> Option<Duration> {
        let dt = self.last.map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32().min(0.1)
        });
        // After a rest the first picture starts from where everything stood.
        let dt = if self.rested { 0.0 } else { dt };
        self.last = Some(now);
        self.follow(view, bounds.size());
        let keys = self.keys;
        let world = self.world.as_mut()?;
        let workers = || view.rooms.iter().flat_map(|room| &room.desks);
        let busy = workers().any(|w| {
            use crate::frame::model::State as Is;
            !w.limited && matches!(w.state, Is::Working | Is::Needs)
        });
        if view.walking {
            // Not from outside, on the way in, and not behind an open card.
            let free = view.keys && world.camera.inside > 0.8;
            let keys = if free { keys } else { Keys::default() };
            world.camera.stroll(dt, keys, &world.plan);
        }
        world
            .camera
            .step(dt, view.walking, self.drag.is_some(), view.still);
        if !view.still {
            world.time += dt;
            world.crew.step(dt);
            world.cat.step(dt, &world.plan, busy);
        }
        if world.weapon.step(dt) {
            world.land(view);
        }
        world.crew.recover(dt);
        let before = view.walking.then(|| world.near(view)).flatten();
        // Somebody only passed on the way does not count: their card would come and go with every desk.
        self.since = if before == self.before {
            self.since + dt
        } else {
            0.0
        };
        self.before = before;
        let near = if before.is_none() || self.since >= LINGERS {
            before
        } else {
            self.near
        };
        let turned = self.near != near;
        self.near = near;
        let played = world.weapon.moves() || world.crew.dizzy();
        let person = keys.any()
            || world.camera.glides()
            || world.camera.flies()
            || world.camera.walks()
            || self.drag.is_some()
            || played
            || turned
            || before != near;
        // One more picture after the last star, or it would stay.
        let ended = std::mem::replace(&mut self.played, played) && !played;
        let lively = !view.still && (busy || world.crew.moves() || world.cat.moves());
        let same = self
            .drawn
            .as_ref()
            .is_some_and(|(held, size)| held == view && *size == bounds.size());
        if person || lively || ended || !same {
            self.paint(view, bounds, busy);
        }
        self.rested = !person && !lively;
        match (person, lively) {
            (true, _) => Some(SMOOTH),
            (_, true) if self.away => Some(AWAY),
            (_, true) => Some(CALM),
            _ => None,
        }
    }

    fn paint(&mut self, view: &View, bounds: Rectangle, busy: bool) {
        let Some(world) = self.world.as_ref() else {
            return;
        };
        let aspect = bounds.width / bounds.height.max(1.0);
        let sight = world.camera.sight(&world.plan, aspect, view.still);
        let moment = Moment {
            rooms: &view.rooms,
            plan: &world.plan,
            shell: &world.shell,
            style: style(view.decor),
            still: &world.still,
            still_stamp: world.hash,
            crew: &world.crew,
            cat: &world.cat,
            camera: &world.camera,
            weapon: &world.weapon,
            calm: view.still,
            time: world.time,
            day: view.day,
            lively: busy && !view.still,
        };
        self.stamp += 1;
        let frame = moment.frame(&sight, self.stamp);
        let lens = self.lens(world, &sight, Rectangle::with_size(bounds.size()));
        let mut words = labels::labels(&lens, &world.plan, &view.rooms, &world.crew);
        let near = self.near.filter(|_| view.picked.is_none());
        words.extend(near.and_then(|near| world.hint(view, near, &lens)));
        self.labels = words;
        self.frame = Some(Arc::new(frame));
        self.drawn = Some((view.clone(), bounds.size()));
    }

    /// Takes a key of the walk. True when it was one.
    fn key(&mut self, code: Code, down: bool) -> bool {
        let held = match code {
            Code::KeyW | Code::ArrowUp => &mut self.keys.ahead,
            Code::KeyS | Code::ArrowDown => &mut self.keys.back,
            Code::KeyA => &mut self.keys.left,
            Code::KeyD => &mut self.keys.right,
            Code::ArrowLeft => &mut self.keys.turn_left,
            Code::ArrowRight => &mut self.keys.turn_right,
            _ => return false,
        };
        *held = down;
        true
    }

    fn swing(&mut self) {
        if let Some(world) = &mut self.world {
            world.weapon.hit();
        }
    }

    /// What a click or E does to somebody.
    fn meet(&mut self, who: Option<Near>, picked: Option<Who>) -> Option<StageMsg> {
        match who {
            Some(Near::Cat) => {
                if let Some(world) = &mut self.world {
                    world.cat.pet();
                }
                None
            }
            Some(Near::Worker(id)) if picked == Some(id) => Some(StageMsg::Pick(None)),
            Some(Near::Worker(id)) => Some(StageMsg::Pick(Some(id))),
            None => picked.map(|_| StageMsg::Pick(None)),
        }
    }
}

impl<M> Stage<'_, M> {
    fn keyboard(&self, state: &mut State, event: &keyboard::Event, shell: &mut Sent<'_, M>) {
        match event {
            keyboard::Event::ModifiersChanged(held) => state.keys.run = held.shift(),
            keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                repeat,
                ..
            } if self.view.walking && self.view.keys => {
                if modifiers.control() || modifiers.alt() || modifiers.logo() {
                    return;
                }
                let escape = matches!(key, Key::Named(keyboard::key::Named::Escape));
                let said = match physical_key {
                    _ if escape && self.view.picked.is_some() => Some(StageMsg::Pick(None)),
                    _ if escape => Some(StageMsg::Leave),
                    Physical::Code(Code::KeyE) if !repeat => {
                        state.meet(state.near, self.view.picked)
                    }
                    Physical::Code(Code::KeyE) => None,
                    Physical::Code(Code::KeyR) => {
                        if let Some(world) = state.world.as_mut().filter(|_| !repeat) {
                            world.weapon.swap();
                        }
                        state.drawn = None;
                        None
                    }
                    Physical::Code(Code::KeyF) => {
                        state.swing();
                        None
                    }
                    Physical::Code(Code::Space) => {
                        if let Some(world) = &mut state.world {
                            world.camera.jump();
                        }
                        None
                    }
                    Physical::Code(code) if state.key(*code, true) => None,
                    _ => return,
                };
                if let Some(said) = said {
                    shell.publish((self.on)(said));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            keyboard::Event::KeyReleased {
                physical_key: Physical::Code(code),
                ..
            } => {
                state.key(*code, false);
            }
            _ => {}
        }
    }

    fn mouse(
        &self,
        state: &mut State,
        event: &mouse::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Sent<'_, M>,
    ) {
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                if let Some(at) = cursor.position_over(bounds) {
                    state.drag = Some(Drag {
                        from: at,
                        last: at,
                        far: 0.0,
                    });
                    iced_winit::hold_pointer(self.view.walking);
                    shell.capture_event();
                }
            }
            mouse::Event::CursorMoved { .. } => {
                let (Some(drag), Some(at)) = (&mut state.drag, cursor.position()) else {
                    return;
                };
                let by = match iced_winit::pointer_moved() {
                    Some((x, y)) => iced::Vector::new(x, y),
                    None => at - drag.last,
                };
                drag.last = at;
                drag.far += by.x.hypot(by.y);
                if by != iced::Vector::ZERO {
                    if let Some(world) = &mut state.world {
                        if self.view.walking {
                            world.camera.glance(by.x, by.y);
                        } else {
                            world.camera.spin(by.x, by.y);
                        }
                    }
                    // A mouse tells of far more moves than the screen has pictures; the next one shows them all.
                    let running = state.last.is_some_and(|at| at.elapsed() < SMOOTH * 4);
                    if !running {
                        shell.request_redraw();
                    }
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                let Some(drag) = state.drag.take() else {
                    return;
                };
                iced_winit::hold_pointer(false);
                shell.request_redraw();
                if drag.on() {
                    return;
                }
                // The names are placed from the corner of the picture.
                let here = drag.from - iced::Vector::new(bounds.x, bounds.y);
                let mut names = state.labels.iter().rev();
                let named = names.find_map(|label| label.named(here));
                let named = named.filter(|_| !self.view.walking).map(Near::Worker);
                let under = || {
                    let world = state.world.as_ref()?;
                    let aspect = bounds.width / bounds.height.max(1.0);
                    let sight = world.camera.sight(&world.plan, aspect, self.view.still);
                    world.under(&self.view, &state.lens(world, &sight, bounds), drag.from)
                };
                let who = named.or_else(under);
                // Inside, a click is a blow, but for Mar3y and an open card.
                if self.view.walking && who != Some(Near::Cat) && self.view.picked.is_none() {
                    state.swing();
                } else if let Some(said) = state.meet(who, self.view.picked) {
                    shell.publish((self.on)(said));
                }
            }
            mouse::Event::WheelScrolled { delta } => {
                if self.view.walking || !cursor.is_over(bounds) {
                    return;
                }
                let by = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
                };
                if let Some(world) = &mut state.world {
                    world.camera.closer(by);
                }
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }
}

/// Hands a finished frame to the renderer.
struct Ready(Option<Arc<Frame>>);

impl shader::Program<()> for Ready {
    type State = ();
    type Primitive = Picture;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Picture {
        Picture(self.0.clone().unwrap_or_default())
    }
}

impl<M> Widget<M, Theme, Renderer> for Stage<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Sent<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if bounds.width < 1.0 || bounds.height < 1.0 {
                    return;
                }
                if let Some(wait) = state.advance(&self.view, bounds, *now) {
                    shell.request_redraw_at(RedrawRequest::At(*now + wait));
                }
                let near = match state.near {
                    Some(Near::Worker(id)) => Some(id),
                    _ => None,
                };
                if near != state.told {
                    state.told = near;
                    shell.publish((self.on)(StageMsg::Near(near)));
                }
            }
            Event::Window(window::Event::Unfocused) => {
                state.away = true;
                state.keys = Keys::default();
                state.drag = None;
                iced_winit::hold_pointer(false);
            }
            Event::Window(window::Event::Focused) => state.away = false,
            // What went down here comes up here, whoever else took it.
            Event::Mouse(event @ mouse::Event::ButtonReleased(_)) => {
                self.mouse(state, event, bounds, cursor, shell);
            }
            Event::Keyboard(
                event
                @ (keyboard::Event::KeyReleased { .. } | keyboard::Event::ModifiersChanged(_)),
            ) => self.keyboard(state, event, shell),
            _ if shell.is_event_captured() => {}
            Event::Keyboard(event) => self.keyboard(state, event, shell),
            Event::Mouse(event) => self.mouse(state, event, bounds, cursor, shell),
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let inside = self.view.walking;
        if state.drag.is_some() && inside {
            mouse::Interaction::Hidden
        } else if state.drag.as_ref().is_some_and(Drag::on) {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) && inside {
            mouse::Interaction::Crosshair
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        if matches!(renderer, Renderer::Secondary(_)) {
            labels::no_card(renderer, style.text_color, bounds);
            return;
        }
        if state.frame.is_none() {
            return;
        }
        let picture: Shader<(), Ready> = Shader::new(Ready(state.frame.clone()));
        let blank = Tree {
            tag: tree::Tag::stateless(),
            state: tree::State::new(()),
            children: Vec::new(),
        };
        Widget::<(), Theme, Renderer>::draw(
            &picture, &blank, renderer, theme, style, layout, cursor, viewport,
        );
        let corner = iced::Vector::new(bounds.x, bounds.y);
        let here = Rectangle::with_size(bounds.size());
        renderer.with_translation(corner, |renderer| {
            labels::draw(renderer, &state.labels, here);
            if self.view.walking && self.view.keys {
                labels::keys(renderer, here);
            }
        });
    }
}
