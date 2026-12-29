//! Pip in the window: the companion's picture, and a click on Pip opens the session that waits for
//! the user. The picture breathes, hops, gestures and looks at the pointer inside its own widget,
//! which asks for its own frames, so none of that rebuilds the screen. The art itself is `ui::pip`.

use crate::app::{App, Msg, PipDrag, PipMsg};
use crate::companion::{Companion, Mood};
use crate::companion_prefs::{minute_of_day, Bond, PipChange, Who};
use crate::duo::{self, Scene};
use crate::gesture::{self, Gesture, Pose, Swing};
use crate::settings::Accent;
use crate::ui::pip::{draw_pip, Pip};
use crate::ui::pip_pair::{self, PAIR};
use chrono::Timelike;
use iced::widget::canvas::{self, Action, Frame};
use iced::widget::mouse_area;
use iced::{mouse, window, Element, Event, Length, Point, Rectangle, Renderer, Theme};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How far the eyes move toward the pointer, in the picture's own units.
const EYE_REACH: f32 = 3.0;
/// Between two pictures of a breathing companion.
const BREATH: Duration = Duration::from_millis(66);
/// Between two pictures of a short gesture.
const GESTURE: Duration = Duration::from_millis(33);
/// The same for the quick ones and in the hand.
const QUICK: Duration = Duration::from_millis(16);
/// A hop this fresh is still shown by a picture that has just come on screen.
/// How long after the first the second companion makes the same gesture.
const AFTER: Duration = Duration::from_millis(450);
const HOP_FRESH: Duration = Duration::from_millis(500);

/// What moves the companion, read from the window when the screen is built.
#[derive(Debug, Clone, Copy)]
pub struct Motion {
    gesture: Option<(Gesture, Instant)>,
    hops: u32,
    hopped_at: Option<Instant>,
    /// Whether any window shows it.
    shown: bool,
    /// Windows asks for reduced motion.
    still: bool,
    reacts: bool,
    late: bool,
    /// Breathing is left out: only hops and gestures move it.
    calm: bool,
}

impl Motion {
    /// For a window that is always on top of other work: breathing alone would redraw it all day.
    pub fn calm(self) -> Self {
        Self { calm: true, ..self }
    }
}

pub fn motion(app: &App) -> Motion {
    Motion {
        gesture: app
            .pip_life
            .play
            .current()
            .filter(|_| crate::app::pip_may_move(app)),
        hops: app.companion.hops(),
        hopped_at: app.companion.hopped_at(),
        shown: crate::wake::seen(app),
        still: app.reduced_motion,
        reacts: app.settings.pip.reacts,
        late: gesture::late(chrono::Local::now().hour()),
        calm: false,
    }
}

/// Pip as a widget of `size` pixels square. A click on Pip is `Msg::PetPressed`.
pub fn pip(pip: Pip, motion: Motion, size: f32) -> Element<'static, Msg> {
    let art = mouse_area(alive(pip, motion, size, false)).on_press(Msg::PetPressed);
    crate::ui::focus::stop(art)
        .press(|| vec![Msg::PetPressed])
        .into()
}

/// The floating Pip: press to drag it, right-click for its menu; its eyes follow the pointer.
pub fn floating(app: &App, now: Instant) -> Element<'static, Msg> {
    let size = crate::app::pip_seat::size(app);
    let eyes = !app.reduced_motion && app.settings.pip.reacts;
    let art = Alive {
        pip: pip_for(app, now),
        motion: motion(app),
        eyes,
        drag: Some(Rc::clone(&app.pip_ui.drag)),
        mate: mate(app, now),
    };
    let art = mouse_area(drawn(art, size))
        .on_press(Msg::Pip(PipMsg::Press))
        .on_release(Msg::Pip(PipMsg::Release))
        .on_right_press(Msg::Pip(PipMsg::Menu))
        .interaction(iced::mouse::Interaction::Idle);
    crate::ui::focus::stop(art)
        .press(|| vec![Msg::PetPressed])
        .into()
}

/// The companion and, at its left, the second one if there is one, each `size` pixels square. A click pets them.
pub fn together(app: &App, size: f32, now: Instant) -> Element<'static, Msg> {
    let art = Alive {
        pip: pip_for(app, now),
        motion: motion(app),
        eyes: false,
        drag: None,
        mate: mate(app, now),
    };
    let art = mouse_area(drawn(art, size)).on_press(Msg::PetPressed);
    crate::ui::focus::stop(art)
        .press(|| vec![Msg::PetPressed])
        .into()
}

/// How wide the picture of [`together`] is.
pub fn wide(app: &App, size: f32) -> f32 {
    size * if app.settings.pip.with.is_some() {
        PAIR
    } else {
        1.0
    }
}

fn mate(app: &App, now: Instant) -> Option<Mate> {
    let who = app.settings.pip.with?;
    let pip = pip_as(app, who, now);
    let since = app
        .pip_life
        .stage
        .since()
        .filter(|_| crate::app::pip_may_move(app) && plays(pip.mood));
    Some(Mate {
        pip: Pip {
            accessory: Some(pip.accessory)
                .filter(|worn| worn.fits(who))
                .unwrap_or_default(),
            ..pip
        },
        bond: app.settings.pip.bond,
        since,
    })
}

/// Whether the two may play while the companion is in this mood: not while it calls and not asleep.
pub fn plays(mood: Mood) -> bool {
    matches!(mood, Mood::Idle | Mood::Working)
}

/// The moving picture itself, with no click of its own.
pub fn alive(pip: Pip, motion: Motion, size: f32, eyes: bool) -> Element<'static, Msg> {
    let art = Alive {
        pip,
        motion,
        eyes,
        drag: None,
        mate: None,
    };
    drawn(art, size)
}

fn drawn(art: Alive, size: f32) -> Element<'static, Msg> {
    let wide = if art.mate.is_some() {
        size * PAIR
    } else {
        size
    };
    iced::widget::canvas(art)
        .width(Length::Fixed(wide))
        .height(Length::Fixed(size))
        .into()
}

/// The same picture with `who` in the companion's place, in the coat saved for it.
pub fn pip_as(app: &App, who: Who, now: Instant) -> Pip {
    let prefs = app.settings.pip.changed(PipChange::Who(who));
    Pip {
        who,
        coat: prefs.worn(app.settings.accent == Accent::Ember),
        ..pip_for(app, now)
    }
}

/// Who the window's companion is, its mood and what it wears; its widget adds the motion.
pub fn pip_for(app: &App, now: Instant) -> Pip {
    let prefs = &app.settings.pip;
    let mood = if app.pip_ui.napping {
        Mood::Sleeping
    } else {
        prefs.mood(app.companion.mood(now), minute_of_day())
    };
    Pip {
        who: prefs.who,
        mood,
        look: (0.0, 0.0),
        pose: Pose::default(),
        breath: 0.0,
        lift: 0.0,
        coat: prefs.worn(app.settings.accent == Accent::Ember),
        accessory: prefs.accessory,
    }
}

struct Alive {
    pip: Pip,
    motion: Motion,
    eyes: bool,
    /// The hand that may hold it.
    drag: Option<Rc<Cell<Option<PipDrag>>>>,
    mate: Option<Mate>,
}

/// The second companion, and the scene the two are in the middle of.
struct Mate {
    pip: Pip,
    bond: Bond,
    since: Option<Instant>,
}

impl Mate {
    /// The scene at `now`, with the first companion at the right.
    fn scene(&self, now: Instant) -> Option<Scene> {
        let passed = now.saturating_duration_since(self.since?);
        (passed < duo::length(self.bond))
            .then(|| duo::scene(self.bond, passed.as_secs_f32()).mirrored())
    }
}

/// What the widget keeps between frames.
#[derive(Default)]
struct Life {
    body: Option<Companion>,
    hops: Option<u32>,
    pointer: Option<Point>,
    look: (f32, f32),
    swing: Swing,
}

impl Alive {
    /// Where it is held, while it is dragged.
    fn held(&self) -> Option<(f32, f32)> {
        self.drag.as_ref()?.get()?.held_at()
    }

    fn gesture(&self, now: Instant) -> Option<(Gesture, f32)> {
        let (gesture, since) = self.motion.gesture?;
        let passed = now.saturating_duration_since(since);
        (passed < gesture.length()).then(|| {
            (
                gesture,
                passed.as_secs_f32() / gesture.length().as_secs_f32(),
            )
        })
    }

    /// Moves the body on to `now` and says when the next picture is due.
    fn step(&self, life: &mut Life, now: Instant) -> Option<Action<Msg>> {
        let body = life.body.get_or_insert_with(|| Companion::new(now));
        let motion = self.motion;
        if life.hops != Some(motion.hops) {
            let fresh = motion
                .hopped_at
                .is_some_and(|at| now.saturating_duration_since(at) < HOP_FRESH);
            if life.hops.is_some() || fresh {
                body.hop();
            }
            life.hops = Some(motion.hops);
        }
        let animate = motion.shown && !motion.still && body.moving(self.pip.mood);
        body.advance(now, animate);
        let held = self.held();
        life.swing = if motion.still || (held.is_none() && life.swing.rests()) {
            Swing::default()
        } else {
            life.swing.at(held.map(|at| at.0), now)
        };
        let swings = !motion.still && (held.is_some() || !life.swing.rests());
        let quick = matches!(
            self.gesture(now),
            Some((
                Gesture::Land
                    | Gesture::Party
                    | Gesture::Shake
                    | Gesture::Play
                    | Gesture::Cup
                    | Gesture::Ful,
                _
            ))
        );
        let plays = self
            .mate
            .as_ref()
            .is_some_and(|mate| mate.scene(now).is_some());
        if !motion.shown {
            None
        } else if animate && body.moving(Mood::Idle) {
            Some(Action::request_redraw())
        } else if swings || quick || plays {
            Some(Action::request_redraw_at(now + QUICK))
        } else if self.gesture(now).is_some() {
            Some(Action::request_redraw_at(now + GESTURE))
        } else {
            (animate && !motion.calm).then(|| Action::request_redraw_at(now + BREATH))
        }
    }

    /// Turns the eyes to the pointer; true when they moved enough to draw again.
    fn look_at(&self, life: &mut Life, at: Point, bounds: Rectangle) -> bool {
        let (x, y) = (at.x - bounds.center_x(), at.y - bounds.center_y());
        let far = x.hypot(y);
        if !self.eyes || far <= 1.0 {
            return false;
        }
        let reach = (far / 200.0).min(1.0) * EYE_REACH;
        let look = (x / far * reach, y / far * reach);
        let moved = (look.0 - life.look.0).hypot(look.1 - life.look.1) > 0.05;
        if moved {
            life.look = look;
        }
        moved
    }

    /// The picture at `now`.
    fn moment(&self, life: &Life, now: Instant) -> Pip {
        let motion = self.motion;
        let mut pip = self.pip;
        let gesture = self.gesture(now);
        let mut pose = gesture.map_or_else(Pose::default, |(gesture, t)| {
            gesture::pose(gesture, t, pip.who)
        });
        if let Some(body) = &life.body {
            if matches!(pip.who, Who::Mishmish | Who::Mar3y)
                && body.moving(pip.mood)
                && gesture.is_none()
                && !motion.still
            {
                pose.tail = (body.sway() + 1.0) * 0.06;
            }
            pip.breath = body.breath();
            pip.lift = if motion.reacts { body.lift() } else { 0.0 };
        }
        if pip.mood == Mood::Idle && gesture.is_none() && motion.late {
            pose.lids = gesture::SLEEPY_LIDS;
        }
        if self.held().is_some() {
            // Awake and reaching out while it hangs from the hand.
            pip.mood = Mood::Idle;
            pose = Pose {
                paws: (6.0, 6.0),
                look: (0.0, 2.0),
                ..Pose::default()
            };
        }
        pose.lean += life.swing.angle;
        pip.pose = pose;
        if self.eyes {
            pip.look = life.look;
        }
        pip
    }
}

impl Alive {
    /// The two at `now`, the second one first, and what they play.
    fn pair(&self, mate: &Mate, life: &Life, now: Instant) -> ([Pip; 2], Option<Scene>) {
        let mut first = self.moment(life, now);
        let mut second = mate.pip;
        let scene = mate.scene(now).filter(|_| self.held().is_none());
        // They do not breathe as one.
        second.breath = -first.breath;
        second.look = first.look;
        if let Some(scene) = &scene {
            for (pip, figure) in [(&mut first, scene.right), (&mut second, scene.left)] {
                pip.mood = Mood::Idle;
                pip.lift = 0.0;
                pip.pose = figure.pose;
            }
            return ([second, first], Some(scene.clone()));
        }
        if self.held().is_some() {
            second.mood = first.mood;
            second.pose = first.pose;
            return ([second, first], None);
        }
        let then = now.checked_sub(AFTER).unwrap_or(now);
        let shared = self.gesture(then).filter(|(gesture, _)| shares(*gesture));
        second.pose = match shared {
            Some((gesture, t)) => gesture::pose(gesture, t, second.who),
            None => Pose {
                lids: first.pose.lids * f32::from(u8::from(self.gesture(now).is_none())),
                ..Pose::default()
            },
        };
        second.pose.lean += life.swing.angle;
        ([second, first], None)
    }
}

/// The gestures the second companion joins in.
fn shares(gesture: Gesture) -> bool {
    matches!(
        gesture,
        Gesture::Blink
            | Gesture::SlowBlink
            | Gesture::LookAround
            | Gesture::Stretch
            | Gesture::Yawn
            | Gesture::Party
            | Gesture::Worry
    )
}

impl canvas::Program<Msg> for Alive {
    type State = Life;

    fn update(
        &self,
        life: &mut Life,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Msg>> {
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if let Some(at) = cursor.position().or(life.pointer) {
                    self.look_at(life, at, bounds);
                }
                self.step(life, *now)
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                life.pointer = Some(*position);
                let at = cursor.position().unwrap_or(*position);
                self.look_at(life, at, bounds).then(Action::request_redraw)
            }
            // Before the press itself, which the area around this reports next.
            Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left | mouse::Button::Right,
            )) if cursor.is_over(bounds) => life
                .pointer
                .or_else(|| cursor.position())
                .map(|at| Action::publish(Msg::Pip(PipMsg::At(at)))),
            _ => None,
        }
    }

    fn draw(
        &self,
        life: &Life,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let now = Instant::now();
        let Some(mate) = &self.mate else {
            let mut frame = Frame::new(renderer, bounds.size());
            draw_pip(&mut frame, self.moment(life, now), bounds.size());
            return vec![frame.into_geometry()];
        };
        let size = bounds.height;
        let mut frame = Frame::with_bounds(renderer, pip_pair::reach(size));
        let (two, scene) = self.pair(mate, life, now);
        pip_pair::draw(&mut frame, two, scene.as_ref(), size);
        vec![frame.into_geometry()]
    }
}
