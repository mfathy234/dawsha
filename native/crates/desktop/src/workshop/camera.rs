//! The two ways to look: from outside, turning and coming closer, and walking about inside.

use super::building::{Plan, CORRIDOR};
use super::math::{lens, lerp, looking, mul, turn, unit, M4, V3};
use super::office::OFFICE;
use std::f32::consts::FRAC_PI_2;

const FAR: f32 = 3000.0;
/// How far the lens sees when something stands round the building, and how low the eye may then come.
const FAR_ROUND: f32 = 7000.0;
const LOW: (f32, f32) = (0.32, 0.14);
/// How high the person's eyes are inside.
const EYES: f32 = 21.0;
/// How wide the building was that the distances below were chosen for.
const WIDE: f32 = 364.0;
/// Where the person stands behind their desk while they review everybody: the place, the eyes and the tilt.
const DESK: (f32, f32) = (-146.0, 75.0);
const DESK_EYES: f32 = 29.0;
const DESK_TILT: f32 = -0.2;
const WALK: f32 = 58.0;
const RUN: f32 = 110.0;
/// How far a pixel of the mouse turns the head.
const LOOK: f32 = 0.0034;
/// How quickly the walk gets to its speed, and comes to rest.
const STARTS: f32 = 14.0;
const STOPS: f32 = 22.0;
/// The longest part of a step that is looked at as one.
const PART: f32 = 2.0;
/// How fast a jump leaves the floor and how fast that is lost: about eight units high.
const JUMP: f32 = 50.0;
const FALL: f32 = 150.0;
const OUTSIDE: f32 = 22.0;
const INSIDE: f32 = 60.0;
/// The widest the lens opens for a place that has to show something long from near by.
const WIDEST: f32 = 100.0;

/// A place to look from, outside.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    around: f32,
    above: f32,
    zoom: f32,
    at: V3,
}

/// The keys that are down while walking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Keys {
    pub ahead: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub turn_left: bool,
    pub turn_right: bool,
    pub run: bool,
}

impl Keys {
    pub fn any(self) -> bool {
        self.ahead || self.back || self.left || self.right || self.turn_left || self.turn_right
    }
}

/// What the lens sees now.
#[derive(Debug, Clone, Copy)]
pub struct Sight {
    pub eye: V3,
    pub lens: M4,
    pub right: V3,
    pub up: V3,
    pub back: V3,
    /// Near, far, the height of the lens at one step away, and its width over its height.
    pub glass: [f32; 4],
    /// How far the eye stands from what it looks at; 0 inside.
    pub off: f32,
}

#[derive(Debug, Clone)]
pub struct Camera {
    now: View,
    goal: View,
    home: View,
    /// 0 outside, 1 inside, and between them on the way.
    pub inside: f32,
    pub x: f32,
    pub z: f32,
    pub heading: f32,
    pub tilt: f32,
    /// How high the eyes are, and whether the person is behind their desk.
    eyes: f32,
    sits: bool,
    gone: f32,
    /// How far the eyes turn away inside, so that a card does not cover who stands before them, and where to.
    aside: f32,
    aside_goal: f32,
    /// Whether the person was inside before.
    been: bool,
    /// How fast the person walks now: along and across the way they look.
    pace: (f32, f32),
    /// How high over the floor the feet are, and how fast they rise.
    feet: f32,
    rise: f32,
    /// Whether something stands round the building: then the first view is lower, to show it.
    open: bool,
    /// How much the place the person was put at has to show to each side, at one step away; 0 once they walk on.
    wide: f32,
}

fn home(plan: &Plan, open: bool) -> View {
    if open {
        return View {
            around: 0.34,
            above: 0.44,
            zoom: 0.92,
            at: [plan.middle(), 16.0, 58.0],
        };
    }
    View {
        around: 0.3,
        above: 0.57,
        zoom: 1.1,
        at: [plan.middle(), 6.0, 73.0],
    }
}

/// How far the eyes stand from what they look at, outside.
fn away(plan: &Plan, aspect: f32, zoom: f32) -> f32 {
    // The nearest corner stands out more, the shorter the building is.
    let whole = plan.whole() * 0.92 + 80.0;
    let wide = (whole / WIDE * 1.717 / aspect).max(0.82);
    690.0 * wide / zoom
}

impl Camera {
    pub fn new(plan: &Plan) -> Self {
        let home = home(plan, false);
        let mut camera = Self {
            open: false,
            wide: 0.0,
            now: home,
            goal: home,
            home,
            inside: 0.0,
            x: 0.0,
            z: 0.0,
            heading: 0.0,
            tilt: 0.0,
            eyes: EYES,
            sits: false,
            aside: 0.0,
            aside_goal: 0.0,
            gone: 0.0,
            been: false,
            pace: (0.0, 0.0),
            feet: 0.0,
            rise: 0.0,
        };
        camera.start();
        camera.been = false;
        camera
    }

    /// The building got wider or narrower.
    pub fn rebuilt(&mut self, plan: &Plan) {
        self.home = home(plan, self.open);
        self.goal.at = self.home.at;
        if !plan.is_free(self.x, self.z) {
            self.start();
        }
    }

    /// Something stands round the building now, or nothing does: the eye goes to the first view of that.
    pub fn look_round(&mut self, plan: &Plan, open: bool) {
        if self.open != open {
            self.open = open;
            self.home = home(plan, open);
            self.goal = self.home;
        }
    }

    /// The same before the first picture: the eye is there at once.
    pub fn opened(mut self, plan: &Plan, open: bool) -> Self {
        self.look_round(plan, open);
        self.now = self.goal;
        self
    }

    pub fn go_home(&mut self) {
        self.goal = self.home;
    }

    /// Goes in where the person last stood, or at the door of their office.
    pub fn enter(&mut self, plan: &Plan) {
        self.pace = (0.0, 0.0);
        if !(self.been && plan.is_free(self.x, self.z)) {
            self.start();
        }
    }

    fn start(&mut self) {
        self.been = true;
        (self.x, self.z) = (-26.0, CORRIDOR + 6.0);
        (self.heading, self.tilt, self.gone) = (-FRAC_PI_2, -0.12, 0.0);
        (self.eyes, self.wide) = (EYES, 0.0);
        (self.feet, self.rise, self.pace) = (0.0, 0.0, (0.0, 0.0));
    }

    /// Stands at a place inside and looks this way, as one who walked there. The lens opens until `wide` to each
    /// side at one step away is in the picture, where the room is too short to step back that far.
    pub fn stand(&mut self, at: (f32, f32), (heading, tilt): (f32, f32), wide: f32) {
        self.start();
        (self.x, self.z) = at;
        (self.heading, self.tilt, self.wide) = (heading, tilt, wide);
    }

    /// Is at this place now, as it was: the room the person stands in moved.
    pub fn carry(&mut self, at: (f32, f32)) {
        (self.x, self.z) = at;
    }

    /// How high the lens is inside, in degrees, for a picture this much wider than high.
    fn opens(&self, aspect: f32) -> f32 {
        let least = (INSIDE.to_radians() / 2.0).tan();
        let most = (WIDEST.to_radians() / 2.0).tan();
        let half = (self.wide / aspect.max(0.1)).clamp(least, most);
        half.atan().to_degrees() * 2.0
    }

    /// Goes behind the desk of the office, or is free to walk again. From outside the person is there at once.
    pub fn sit(&mut self, on: bool) {
        (self.sits, self.wide) = (on, 0.0);
        if on && self.inside < 0.5 {
            (self.x, self.z) = DESK;
            (self.heading, self.tilt, self.eyes) = (FRAC_PI_2, DESK_TILT, DESK_EYES);
        }
        (self.pace, self.been) = ((0.0, 0.0), true);
    }

    fn off_seat(&self) -> f32 {
        if !self.sits {
            return 0.0;
        }
        let turned = turn(self.heading, FRAC_PI_2, 1.0) - self.heading;
        (self.x - DESK.0).hypot(self.z - DESK.1)
            + (self.eyes - DESK_EYES).abs()
            + (turned.abs() + (self.tilt - DESK_TILT).abs()) * 40.0
    }

    pub fn spin(&mut self, dx: f32, dy: f32) {
        self.goal.around = (self.goal.around - dx * 0.006).clamp(-0.95, 0.95);
        let low = if self.open { LOW.1 } else { LOW.0 };
        self.goal.above = (self.goal.above + dy * 0.005).clamp(low, 1.25);
    }

    pub fn glance(&mut self, dx: f32, dy: f32) {
        self.heading -= dx * LOOK;
        self.tilt = (self.tilt - dy * LOOK).clamp(-1.1, 0.9);
    }

    pub fn closer(&mut self, by: f32) {
        self.goal.zoom = (self.goal.zoom * (by * 0.12).exp()).clamp(0.6, 5.0);
    }

    /// Leaves room at the right for a card that covers this share of the picture.
    pub fn make_room(&mut self, covered: f32, aspect: f32) {
        let half = (INSIDE.to_radians() / 2.0).tan() * aspect;
        self.aside_goal = (covered * half).atan();
    }

    /// Comes up to a worker, who then stands beside such a card, or goes back to the middle.
    pub fn look_at(&mut self, place: Option<(f32, f32)>, plan: &Plan, covered: f32, aspect: f32) {
        match place {
            Some((x, z)) => {
                self.goal.zoom = self.goal.zoom.max(1.9 * plan.whole() / WIDE);
                let half = (OUTSIDE.to_radians() / 2.0).tan() * aspect;
                let right = covered * half * away(plan, aspect, self.goal.zoom);
                let (s, c) = self.goal.around.sin_cos();
                self.goal.at = [x + c * right, 8.0, z + 8.0 - s * right];
            }
            None => {
                self.goal.at = self.home.at;
                self.goal.zoom = self.home.zoom;
            }
        }
    }

    /// Jumps, from the floor only.
    pub fn jump(&mut self) {
        if !self.flies() {
            self.rise = JUMP;
        }
    }

    pub fn flies(&self) -> bool {
        self.feet > 0.0 || self.rise > 0.0
    }

    fn fall(&mut self, dt: f32) {
        if !self.flies() {
            return;
        }
        self.feet += (self.rise - FALL * dt / 2.0) * dt;
        self.rise -= FALL * dt;
        if self.feet <= 0.0 {
            (self.feet, self.rise) = (0.0, 0.0);
        }
    }

    /// One step of the walk. Walls stop one direction and leave the other, so the person slides along them.
    pub fn stroll(&mut self, dt: f32, keys: Keys, plan: &Plan) {
        self.fall(dt);
        let way = |on: bool, off: bool| f32::from(u8::from(on)) - f32::from(u8::from(off));
        self.heading += way(keys.turn_left, keys.turn_right) * dt * 2.1;
        let (ahead, side) = (way(keys.ahead, keys.back), way(keys.right, keys.left));
        let long = ahead.hypot(side).max(1.0);
        let fast = if keys.run { RUN } else { WALK } / long;
        let goal = (ahead * fast, side * fast);
        let rests = goal == (0.0, 0.0);
        let share = 1.0 - (-dt * if rests { STOPS } else { STARTS }).exp();
        self.pace.0 += (goal.0 - self.pace.0) * share;
        self.pace.1 += (goal.1 - self.pace.1) * share;
        if !rests {
            // Whoever walks on sees as always again.
            self.wide *= 1.0 - share;
        }
        if rests && self.pace.0.hypot(self.pace.1) < 1.0 {
            self.pace = (0.0, 0.0);
            return;
        }
        let (ahead, side) = (self.pace.0 * dt, self.pace.1 * dt);
        // In short parts, or a slow picture would carry the person through a wall.
        let parts = (ahead.hypot(side) / PART).ceil().max(1.0);
        for _ in 0..parts as u32 {
            self.walk((ahead / parts, side / parts), plan);
        }
    }

    fn walk(&mut self, (ahead, side): (f32, f32), plan: &Plan) {
        let (s, c) = self.heading.sin_cos();
        let (dx, dz) = (s * ahead - c * side, c * ahead + s * side);
        // Whoever stands in something, because it was put there just now, may walk out of it.
        let stuck = !plan.is_free(self.x, self.z);
        if stuck || plan.is_free(self.x + dx, self.z) {
            self.x += dx;
        }
        if stuck || plan.is_free(self.x, self.z + dz) {
            self.z += dz;
        }
        if stuck {
            self.x = self.x.clamp(6.0 - OFFICE, plan.width - 6.0);
            self.z = self.z.clamp(6.0, super::building::DEPTH - 7.0);
        }
        self.gone += ahead.hypot(side);
    }

    /// Whether the person still walks, also after the last key went up.
    pub fn walks(&self) -> bool {
        self.pace != (0.0, 0.0)
    }

    /// Glides towards where it should be. `still` is there at once.
    pub fn step(&mut self, dt: f32, walking: bool, held: bool, still: bool) {
        let share = |speed: f32| {
            if still {
                1.0
            } else {
                1.0 - (-dt * speed).exp()
            }
        };
        // In the hand it follows the mouse at once; by itself it glides.
        let near = share(if held { 30.0 } else { 6.0 });
        let to = |a: f32, b: f32| a + (b - a) * near;
        self.now = View {
            around: to(self.now.around, self.goal.around),
            above: to(self.now.above, self.goal.above),
            zoom: to(self.now.zoom, self.goal.zoom),
            at: lerp(self.now.at, self.goal.at, near),
        };
        self.aside = to(self.aside, self.aside_goal);
        if self.sits {
            let near = share(4.5);
            self.x += (DESK.0 - self.x) * near;
            self.z += (DESK.1 - self.z) * near;
            self.eyes += (DESK_EYES - self.eyes) * near;
            self.tilt += (DESK_TILT - self.tilt) * near;
            self.heading = turn(self.heading, FRAC_PI_2, near);
        }
        if !walking {
            // A jump that the walk ended lands all the same.
            self.fall(dt);
        }
        let end = if walking { 1.0 } else { 0.0 };
        self.inside += (end - self.inside) * share(6.5);
        if (end - self.inside).abs() < 0.002 {
            self.inside = end;
        }
        if !self.glides() {
            (self.now, self.aside) = (self.goal, self.aside_goal);
        }
    }

    /// The up and down of the person's steps, from -1 to 1.
    pub fn sway(&self) -> f32 {
        let fast = (self.pace.0.hypot(self.pace.1) / WALK).min(1.0);
        (self.gone * 0.28).sin() * fast
    }

    /// Whether it is still on its way.
    pub fn glides(&self) -> bool {
        let (a, b) = (self.now, self.goal);
        let apart = (a.around - b.around).abs()
            + (a.above - b.above).abs()
            + (a.zoom - b.zoom).abs()
            + (self.aside - self.aside_goal).abs()
            + (0..3).map(|i| (a.at[i] - b.at[i]).abs()).sum::<f32>() / 50.0;
        apart > 0.002 || self.off_seat() > 0.3 || (self.inside > 0.0 && self.inside < 1.0)
    }

    /// Which side is nearer: the outer wall there is left out.
    pub fn around(&self) -> f32 {
        self.now.around
    }

    /// The eyes inside, and where they look.
    pub fn aim(&self) -> (V3, V3) {
        let (hs, hc) = self.heading.sin_cos();
        let (ts, tc) = self.tilt.sin_cos();
        let eye = [self.x, self.eyes + self.feet, self.z];
        (eye, [hs * tc, ts, hc * tc])
    }

    /// `still` leaves out the up and down of the steps.
    pub fn sight(&self, plan: &Plan, aspect: f32, still: bool) -> Sight {
        let sway = if still { 0.0 } else { self.sway() * 0.3 };
        let (s, c) = self.now.around.sin_cos();
        let (up, flat) = self.now.above.sin_cos();
        let away = away(plan, aspect, self.now.zoom);
        let out = [s * flat * away, up * away, c * flat * away];
        let outside = [0, 1, 2].map(|i| self.now.at[i] + out[i]);
        let within = [self.x, self.eyes + self.feet + sway, self.z];
        let (hs, hc) = (self.heading - self.aside).sin_cos();
        let (ts, tc) = self.tilt.sin_cos();
        let eye = lerp(outside, within, self.inside);
        let ahead = lerp(
            unit([-out[0], -out[1], -out[2]]),
            [hs * tc, ts, hc * tc],
            self.inside,
        );
        let near = if self.inside > 0.0 { 1.0 } else { 20.0 };
        let fov = OUTSIDE + (self.opens(aspect) - OUTSIDE) * self.inside;
        let turned = looking(eye, ahead);
        let far = if self.open { FAR_ROUND } else { FAR };
        Sight {
            eye,
            off: if self.inside > 0.5 { 0.0 } else { away },
            lens: mul(&lens(fov, aspect, near, far), &turned),
            right: [turned[0], turned[4], turned[8]],
            up: [turned[1], turned[5], turned[9]],
            back: [turned[2], turned[6], turned[10]],
            glass: [near, far, (fov.to_radians() / 2.0).tan(), aspect],
        }
    }
}
