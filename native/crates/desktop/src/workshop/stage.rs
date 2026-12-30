//! The widget that shows the workshop, turns it, and lets the person walk inside.

use super::camera::{Keys, Sight};
use super::drag::Drag;
use super::facts::{Room, Who};
use super::gpu::{Frame, Picture};
use super::labels::{self, Label, Lens, Look};
use super::looks::style;
use super::picture::Moment;
use super::planning::{self, Board};
use super::review::Review;
use super::world::{Near, World};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{mouse, renderer, Clipboard, Renderer as _, Shell as Sent, Widget};
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{self, Key};
use iced::widget::shader::{self, Shader};
use iced::window::{self, RedrawRequest};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The time between two pictures: while the person moves, while somebody works, and while another program has the
/// keyboard.
const SMOOTH: Duration = Duration::from_millis(8);
const CALM: Duration = Duration::from_millis(33);
const AWAY: Duration = Duration::from_millis(125);
/// The same while nobody works and nothing moves but two who talk.
const IDLE: Duration = Duration::from_millis(66);
/// How long somebody stands before the person until it counts, in seconds.
const LINGERS: f32 = 0.2;
/// How long after a turn of the head the pictures go on without a pause.
const TURNS: Duration = Duration::from_millis(250);

/// What the person did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageMsg {
    /// Chose a worker, or nobody.
    Pick(Option<Who>),
    /// Left the walk.
    Leave,
    /// Rang the bell: everybody comes into the office.
    Call,
    /// Everybody who was called is there.
    Gathered,
    /// The next one steps up, or the one before.
    Turn(bool),
    /// Wants to type to the one whose turn it is.
    Type,
    /// Somebody else stands before the person now, or nobody.
    Near(Option<Who>),
    /// This PC cannot draw the 3D view.
    NoCard,
    /// Wants the next page of the board in their office.
    Page,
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
    /// Who is called into the office, and whose turn it is.
    pub review: Option<Review>,
    /// Goes up each time the person asks for the first view again.
    pub resets: u32,
    /// The runs that have a planning room.
    pub plans: Vec<Board>,
    /// Where the person asked to stand: a number that goes up with each press, the run, and whether close to its
    /// board.
    pub stand: Option<(u32, u64, bool)>,
    /// The page on the board of the person's office.
    pub slate: super::slate::Slate,
}

/// How much taller a person is than one of the little figures, in the looks with people.
const TALLER: f32 = 14.0;
/// How far from the edge of the picture the kept pointer stops.
const FENCE: f32 = 8.0;

#[derive(Default)]
struct State {
    world: Option<World>,
    last: Option<Instant>,
    frame: Option<Arc<Frame>>,
    labels: Vec<Label>,
    stamp: u64,
    keys: Keys,
    drag: Option<Drag>,
    /// Inside, the pointer is kept in the middle and the mouse turns the head.
    kept: Option<Drag>,
    /// The person went to another window: the mouse is theirs until they click here again.
    free: bool,
    /// When the head last turned.
    looked: Option<Instant>,
    /// How far the names have gone up to make room, and whether one is still on its way.
    lifts: labels::Lifts,
    eases: bool,
    /// Nothing moved in the last picture.
    rested: bool,
    /// Who stands before the person this moment, and for how long.
    before: Option<Near>,
    since: f32,
    near: Option<Near>,
    /// What the page was told of it.
    told: Option<Who>,
    played: bool,
    /// Whether the page was told that everybody is there.
    gathered: bool,
    picked: Option<Who>,
    /// Where the chosen one stood when the camera last turned to them.
    aimed: Option<(f32, f32)>,
    walking: bool,
    resets: u32,
    /// The last place the person asked to stand at.
    stood: u32,
    away: bool,
    drawn: Option<(View, Size)>,
}

impl Drop for State {
    fn drop(&mut self) {
        // The page may be left in the middle of a look around.
        if self.drag.is_some() {
            iced_winit::hold_pointer(false);
        }
        if self.kept.is_some() {
            iced_winit::keep_pointer(None);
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

impl State {
    fn lens<'a>(&self, world: &World, sight: &'a Sight, bounds: Rectangle) -> Lens<'a> {
        Lens {
            sight,
            bounds,
            inside: (world.camera.inside > 0.5).then_some((world.camera.x, world.camera.z)),
            tall: if world.crew.tall { TALLER } else { 0.0 },
        }
    }

    /// Takes over what changed since the last picture.
    fn follow(&mut self, view: &View, size: Size) {
        let world = self.world.get_or_insert_with(|| World::new(view));
        world.rebuild(view);
        let called = view.review.is_some();
        let turned = world.crew.review.is_some() != called;
        world.crew.review.clone_from(&view.review);
        world
            .crew
            .follow(&view.rooms, &world.plan, view.still, Instant::now());
        let tall = world.crew.tall;
        world
            .planners
            .follow(&view.plans, &world.plan, tall, view.still);
        if view.resets != self.resets {
            self.resets = view.resets;
            world.camera.go_home();
        }
        if view.walking != self.walking {
            self.walking = view.walking;
            self.keys = Keys::default();
            self.drag = None;
            iced_winit::hold_pointer(false);
            self.free = false;
            if view.walking {
                world.camera.enter(&world.plan);
            }
        }
        if let Some((count, run, close)) = view.stand.filter(|stand| stand.0 != self.stood) {
            self.stood = count;
            let at = view.plans.iter().position(|board| board.key == run);
            let mut spots = world.plan.spots.iter();
            if let Some(spot) = spots.find(|spot| at.is_some() && spot.board == at) {
                let to = planning::stand(spot.x, spot.z, close);
                world.camera.stand(to.at, (to.heading, to.tilt), to.wide);
                // The mouse stays the person's, for the panel beside the picture.
                self.free = true;
            }
        }
        if turned {
            (self.gathered, self.keys, self.drag) = (false, Keys::default(), None);
            iced_winit::hold_pointer(false);
            world.camera.sit(called);
        }
        if !view.keys {
            self.keys = Keys::default();
        }
        let place = view.picked.and_then(|who| world.crew.men.get(&who.session));
        let place = place.map(|man| man.walk.place());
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

    /// Takes the pointer for the walk, or gives it back for a card, a dialog or the way out.
    fn keep(&mut self, view: &View, bounds: Rectangle) {
        let walks = view.walking && view.keys && view.review.is_none();
        let middle = bounds.center();
        if walks && view.picked.is_none() && !self.free && !self.away {
            // A little inside the picture, so that no click ends on what is beside it.
            let inside = bounds.shrink(FENCE);
            iced_winit::keep_pointer(Some(iced_winit::Keep {
                at: (middle.x, middle.y),
                inside: (
                    inside.x,
                    inside.y,
                    inside.x + inside.width,
                    inside.y + inside.height,
                ),
            }));
            self.kept
                .get_or_insert_with(|| Drag::new(middle, mouse::Button::Left));
            self.drag = None;
        } else if self.kept.take().is_some() {
            iced_winit::keep_pointer(None);
        }
    }

    /// Whether the head turned a moment ago.
    fn looks(&self) -> bool {
        self.looked.is_some_and(|at| at.elapsed() < TURNS)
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
        self.keep(view, bounds);
        // The button came up over something else.
        if view.walking && self.drag.as_mut().is_some_and(Drag::lost) {
            self.drag = None;
        }
        let (keys, looks) = (self.keys, self.looks());
        let world = self.world.as_mut()?;
        let workers = || view.rooms.iter().flat_map(|room| &room.desks);
        let busy = workers().any(|w| {
            use crate::frame::model::State as Is;
            !w.limited && matches!(w.state, Is::Working | Is::Needs)
        });
        let called = view.review.is_some();
        if view.walking && !called {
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
            world.planners.step(dt);
            world.cat.step(dt, &world.plan, busy);
        }
        if world.weapon.step(dt) {
            world.land(view);
        }
        for who in world.darts.step(dt) {
            world.crew.take_hit(who);
        }
        world.crew.recover(dt);
        world.cast(view, dt);
        let before = (view.walking && !called)
            .then(|| world.near(view))
            .flatten();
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
        let played = world.weapon.moves() || world.darts.fly() || world.crew.dizzy();
        let person = keys.any()
            || world.camera.glides()
            || world.camera.flies()
            || world.camera.walks()
            || self.drag.is_some()
            || looks
            || self.eases
            || played
            || turned
            || before != near;
        // One more picture after the last star, or it would stay.
        let ended = std::mem::replace(&mut self.played, played) && !played;
        let acts = world.cat.moves() || world.staff.moves() || world.planners.moves();
        let lively = !view.still && (busy || world.crew.moves() || acts);
        // Two who only talk need few pictures.
        let quiet = !busy && !acts && world.crew.only_talks();
        let same = self
            .drawn
            .as_ref()
            .is_some_and(|(held, size)| held == view && *size == bounds.size());
        if person || lively || ended || !same {
            self.paint(view, bounds, busy, dt);
        }
        self.rested = !person && !lively;
        match (person, lively) {
            (true, _) => Some(SMOOTH),
            (_, true) if self.away => Some(AWAY),
            (_, true) if quiet => Some(IDLE),
            (_, true) => Some(CALM),
            _ => None,
        }
    }

    fn paint(&mut self, view: &View, bounds: Rectangle, busy: bool, dt: f32) {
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
            staff: &world.staff,
            cat: &world.cat,
            camera: &world.camera,
            weapon: &world.weapon,
            darts: &world.darts,
            calm: view.still,
            time: world.time,
            day: view.day,
            lively: busy && !view.still,
            plans: &view.plans,
            planners: &world.planners,
            high: bounds.height,
            slate: &view.slate,
        };
        self.stamp += 1;
        let frame = moment.frame(&sight, self.stamp);
        let lens = self.lens(world, &sight, Rectangle::with_size(bounds.size()));
        let told = (view.rooms.as_slice(), view.plans.as_slice());
        let mut words = labels::labels(&lens, &world.plan, told, &world.crew);
        let near = self.near.filter(|_| view.picked.is_none());
        self.eases = self.lifts.ease(&mut words, dt, view.still);
        words.extend(super::card_print::prints(&lens, world, view));
        words.extend(super::slate::prints(&lens, world, view));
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
        // Not in a planning room: there the hands are empty.
        if let Some(world) = self.world.as_mut().filter(|world| !world.plans()) {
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
            Some(Near::Bell) => Some(StageMsg::Call),
            Some(Near::Slate) => Some(StageMsg::Page),
            Some(Near::Board) => {
                self.free = true;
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
                    _ if self.view.review.is_some() => match physical_key {
                        _ if escape => Some(StageMsg::Leave),
                        Physical::Code(Code::ArrowRight) if !repeat => Some(StageMsg::Turn(true)),
                        Physical::Code(Code::ArrowLeft) if !repeat => Some(StageMsg::Turn(false)),
                        Physical::Code(Code::KeyE) if !repeat => Some(StageMsg::Type),
                        _ => None,
                    },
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

    /// Whether a click takes the mouse for the walk again.
    fn asks(&self) -> bool {
        self.view.walking && self.view.picked.is_none() && self.view.review.is_none()
    }

    /// What a click at `at` does: it opens a name, hits, pets Mar3y or rings the bell.
    fn click(&self, state: &mut State, at: Point, bounds: Rectangle, shell: &mut Sent<'_, M>) {
        // The names are placed from the corner of the picture.
        let here = at - iced::Vector::new(bounds.x, bounds.y);
        let mut names = state.labels.iter().rev();
        let named = names.find_map(|label| label.named(here));
        let named = named.filter(|_| !self.view.walking).map(Near::Worker);
        let under = || {
            let world = state.world.as_ref()?;
            let aspect = bounds.width / bounds.height.max(1.0);
            let sight = world.camera.sight(&world.plan, aspect, self.view.still);
            world.under(&self.view, &state.lens(world, &sight, bounds), at)
        };
        let who = named.or_else(under);
        // Inside, a click is a blow, but for Mar3y and an open card.
        let hits = self.view.walking && self.view.picked.is_none();
        let hits = hits && self.view.review.is_none();
        if hits && !matches!(who, Some(Near::Cat | Near::Bell)) {
            state.swing();
        } else if let Some(said) = state.meet(who, self.view.picked) {
            shell.publish((self.on)(said));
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
            mouse::Event::ButtonPressed(button) if state.kept.is_some() => {
                if *button == mouse::Button::Left {
                    self.click(state, bounds.center(), bounds, shell);
                    shell.request_redraw();
                }
                shell.capture_event();
            }
            mouse::Event::ButtonPressed(button @ (mouse::Button::Left | mouse::Button::Right)) => {
                let at = cursor.position_over(bounds);
                if let Some(at) = at.filter(|_| state.drag.is_none()) {
                    if state.free && self.asks() {
                        state.free = false;
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                    state.drag = Some(Drag::new(at, *button));
                    iced_winit::hold_pointer(self.view.walking && self.view.review.is_none());
                    shell.capture_event();
                }
            }
            mouse::Event::CursorMoved { .. } => {
                let turns = state.kept.is_some();
                let Some(drag) = state.kept.as_mut().or(state.drag.as_mut()) else {
                    return;
                };
                let by = drag.follow(cursor);
                if by != iced::Vector::ZERO {
                    if let Some(world) = &mut state.world {
                        if self.view.review.is_some() {
                            // Behind the desk the person looks at whoever steps up.
                        } else if self.view.walking {
                            world.camera.glance(by.x, by.y);
                        } else {
                            world.camera.spin(by.x, by.y);
                        }
                    }
                    // A mouse tells of far more moves than the screen has pictures; the next one shows them all.
                    let running = state.last.is_some_and(|at| at.elapsed() < SMOOTH * 4);
                    let running = running && (!turns || state.looks());
                    if turns {
                        state.looked = Some(Instant::now());
                    }
                    if !running {
                        shell.request_redraw();
                    }
                }
            }
            mouse::Event::ButtonReleased(button) => {
                let Some(drag) = state.drag.take_if(|drag| drag.button == *button) else {
                    return;
                };
                iced_winit::hold_pointer(false);
                shell.request_redraw();
                if !drag.on() && drag.button == mouse::Button::Left {
                    self.click(state, drag.from, bounds, shell);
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
        renderer: &Renderer,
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
                if matches!(renderer, Renderer::Secondary(_)) {
                    shell.publish((self.on)(StageMsg::NoCard));
                    return;
                }
                if let Some(wait) = state.advance(&self.view, bounds, *now) {
                    shell.request_redraw_at(RedrawRequest::At(*now + wait));
                }
                let near = match state.near {
                    Some(Near::Worker(id)) => Some(id),
                    _ => None,
                };
                let here = state.world.as_ref().is_some_and(|world| {
                    world.crew.gathered() && world.camera.inside > 0.98 && !world.camera.glides()
                });
                if here && !state.gathered {
                    state.gathered = true;
                    shell.publish((self.on)(StageMsg::Gathered));
                }
                if near != state.told {
                    state.told = near;
                    shell.publish((self.on)(StageMsg::Near(near)));
                }
            }
            Event::Window(window::Event::Unfocused) => {
                (state.away, state.free) = (true, self.view.walking);
                state.keep(&self.view, bounds);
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
        let inside = self.view.walking && self.view.review.is_none();
        if self.view.review.is_some() {
            mouse::Interaction::default()
        } else if state.kept.is_some() || (state.drag.is_some() && inside) {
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
                let called = self.view.review.is_some();
                let look = match state.kept {
                    Some(_) => Look::Mouse,
                    None if state.free && self.asks() => Look::Asks,
                    None => Look::Drag,
                };
                labels::keys(renderer, here, called, self.view.card, look);
                if state.kept.is_some() {
                    labels::aim(renderer, here);
                }
            }
        });
    }
}
