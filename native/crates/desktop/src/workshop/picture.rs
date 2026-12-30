//! One moment of the workshop as blocks and lights.

use super::blocks::{chance, linear, Blocks, Place};
use super::building::SEAT;
use super::building::{Plan, Shell};
use super::camera::{Camera, Sight};
use super::cat::Cat;
use super::crew::{pose, Crew, Man, Stand, DIZZY, FLIGHT, NOTE, PARTY, TABLE, WRITES};
use super::darts::Darts;
use super::facts::{Room, Who, Worker};
use super::gpu::{Frame, LAMPS, ROUND, SCENE};
use super::looks::Style;
use super::math::{flat, looking, mul, unit, V3};
use super::people::{self, Doing, Pose};
use super::persons::{self, Flesh};
use super::planners::Planners;
use super::planning::Board;
use super::staff::Staff;
use super::weapon::Weapon;
use crate::frame::model::State;
use std::sync::Arc;

const METAL: u32 = 0x6b_747d;
/// Boxes a shelf holds, and crates that stand beside a desk.
const SHELF: usize = 5;
const STACK: usize = 6;
/// Notes that hang under a shelf.
const NOTES: usize = 6;
/// Nearer than this to the eyes somebody is not drawn: they would fill the picture.
const TOO_NEAR: f32 = 9.0;
/// The sun is lower at the left, so shadows fall to the back right.
const SUN: V3 = [148.0, 330.0, 228.0];

/// What the picture is made from.
pub struct Moment<'a> {
    pub rooms: &'a [Room],
    pub plan: &'a Plan,
    pub shell: &'a Shell,
    /// The look of the building: its lamps, its benches and Mar3y's bed.
    pub style: &'a dyn Style,
    pub still: &'a Arc<Blocks>,
    pub still_stamp: u64,
    pub crew: &'a Crew,
    /// The people of the white office; nobody in the other looks.
    pub staff: &'a Staff,
    pub cat: &'a Cat,
    pub camera: &'a Camera,
    pub time: f32,
    pub day: bool,
    pub weapon: &'a Weapon,
    pub darts: &'a Darts,
    /// Whether nothing may move by itself.
    pub calm: bool,
    /// Whether things float, flicker and steam.
    pub lively: bool,
    /// The runs that have a planning room, and who is in those rooms.
    pub plans: &'a [Board],
    pub planners: &'a Planners,
    /// How high the picture is, in pixels: it says from how far the cards can be read.
    pub high: f32,
    /// The page on the board of the person's office.
    pub slate: &'a super::slate::Slate,
}

struct Out {
    solid: Blocks,
    clear: Blocks,
    flesh: Flesh,
    lamps: Vec<(V3, V3, f32)>,
}

/// The colour of a light: its plain numbers, as the picture this was drawn after has them.
fn times(color: u32, by: f32) -> V3 {
    [16, 8, 0].map(|shift| f32::from((color >> shift) as u8) / 255.0 * by)
}

/// The spring of the whole app: a little past the end, then at rest.
pub fn spring(t: f32) -> f32 {
    if t >= 1.0 {
        1.0
    } else {
        1.0 - (-6.2 * t).exp() * (5.2 * t).cos()
    }
}

impl Moment<'_> {
    pub fn frame(&self, sight: &Sight, stamp: u64) -> Frame {
        let mut out = Out {
            solid: Blocks::default(),
            clear: self.shell.glass.clone(),
            flesh: Flesh::default(),
            lamps: Vec::new(),
        };
        let within = self.camera.inside > 0.5;
        let around = self.camera.around();
        for (wall, shows) in [
            (&self.shell.left, within || around > 0.06),
            (&self.shell.right, within || around < -0.06),
            (&self.shell.front, within),
        ] {
            if shows {
                out.solid.0.extend_from_slice(&wall.0);
            }
        }
        if within {
            out.clear.0.extend_from_slice(&self.shell.roof_glass.0);
        }
        for room in 0..self.rooms.len() {
            for desk in 0..super::facts::DESKS {
                self.desk(&mut out, sight, room, desk);
            }
        }
        let read = super::slate::reads(&sight.lens, self.high);
        super::slate::draw(&mut out.solid, self.slate, read);
        super::planning_draw::draw(self, sight, &mut out.solid, &mut out.flesh);
        self.cat.draw(&mut out.solid, self.time, self.style.bed());
        self.corridor(&mut out);
        self.lights(&mut out, sight);
        self.round(&mut out.solid, sight);
        if within {
            self.darts.draw(&mut out.solid, self.calm);
        }
        // In a planning room the hands are empty: a toy would hide the board.
        let plans = self.plan.board_at(self.camera.x, self.camera.z).is_some();
        if within && self.crew.review.is_none() && !plans {
            self.weapon
                .draw(&mut out.solid, sight, self.camera, self.calm);
        }
        let sky = if within {
            let [r, g, b] = linear(if self.day { 0xa9_d3ec } else { 0x0a_1020 });
            [r, g, b, 1.0]
        } else {
            [0.0; 4]
        };
        Frame {
            stamp,
            still: self.still.clone(),
            still_stamp: self.still_stamp,
            scene: self.scene(sight, &out.lamps),
            moving: out.solid,
            clear: out.clear,
            people: out.flesh.points,
            people_order: out.flesh.order,
            sky,
            glass: sight.glass,
            round: 14.0,
        }
    }

    /// The numbers of the shader's `Scene`, in its order.
    fn scene(&self, sight: &Sight, lamps: &[(V3, V3, f32)]) -> Vec<f32> {
        let middle = [self.plan.middle(), 0.0, 72.0];
        let half = (self.plan.whole() / 2.0 + 10.0).hypot(85.0) + 20.0;
        let away = half + 300.0;
        let from = unit(SUN);
        let eye = [0, 1, 2].map(|i| middle[i] + from[i] * away);
        let sun = mul(
            &flat(half, 10.0, away * 2.0),
            &looking(eye, from.map(|v| -v)),
        );
        let (sky, ground, shine) = if self.day {
            let [sky, ground, sun] = self.style.daylight();
            (
                times(sky.0, sky.1),
                times(ground.0, ground.1),
                times(sun.0, sun.1),
            )
        } else {
            (
                times(0x8f_a0d8, 0.34),
                times(0x3a_2c3a, 0.34),
                times(0x9d_b2f0, 0.32),
            )
        };
        let mut numbers = Vec::with_capacity(SCENE);
        numbers.extend(sight.lens);
        numbers.extend(sun);
        for color in [sky, ground, shine] {
            numbers.extend(color);
            numbers.push(0.0);
        }
        numbers.extend(from);
        numbers.push(lamps.len().min(LAMPS) as f32);
        for (at, color, reach) in lamps.iter().take(LAMPS) {
            numbers.extend(at);
            numbers.push(*reach);
            numbers.extend(color);
            numbers.push(0.0);
        }
        numbers.resize(SCENE - ROUND, 0.0);
        numbers.extend(self.sky(sight));
        numbers
    }

    /// The sky and the fading of far things, as the end of the shader's `Scene` reads them.
    fn sky(&self, sight: &Sight) -> [f32; ROUND] {
        let mut numbers = [0.0; ROUND];
        let Some(sky) = self.shell.sky else {
            return numbers;
        };
        let more = (sight.off - 640.0).max(0.0);
        let time = if self.calm { 0.0 } else { self.time };
        // How wide a pixel is one step away, for a picture some 700 high: stars are a little more.
        let pixel = sight.glass[2] * 2.0 / 700.0 * 1.3;
        let orb = f32::from(u8::from(sky.orb.is_some()));
        let rows = [
            (times(sky.fog, 1.0), 1.0),
            ([sky.reach.0 + more, sky.reach.1 + more, time], sky.stars),
            (sight.eye, pixel),
            (times(sky.zenith, 1.0), 0.0),
            (times(sky.horizon, 1.0), 0.0),
            (times(sky.fog, 1.0), 0.0),
            (times(sky.orb.unwrap_or(0), 1.0), orb),
        ];
        for (row, ([a, b, c], d)) in numbers.as_chunks_mut::<4>().0.iter_mut().zip(rows) {
            row.copy_from_slice(&[a, b, c, d]);
        }
        numbers
    }

    /// The sky behind everything and what moves by itself round the building.
    fn round(&self, out: &mut Blocks, sight: &Sight) {
        if self.shell.sky.is_some() {
            out.sky(sight.eye);
            let time = if self.calm { 0.0 } else { self.time };
            self.shell.adrift.draw(out, time);
        }
    }

    fn desk(&self, out: &mut Out, sight: &Sight, room: usize, desk: usize) {
        let Some((x, z)) = self.plan.desk(room, desk) else {
            return;
        };
        let at = Place::HERE.moved(x, 0.0, z);
        let worker = self.rooms.get(room).and_then(|r| r.desks.get(desk));
        let man = worker.and_then(|w| self.crew.men.get(&w.id));
        let held = worker.zip(man);
        let seated = man.is_some_and(|m| m.seated);
        let works = worker.is_some_and(|w| w.state == State::Working && !w.limited);
        let asks = worker.is_some_and(|w| w.state == State::Needs && !w.limited) && seated;
        let tall = self.style.people();
        if tall {
            self.seat(out, &at, held.filter(|_| seated), works || asks);
        } else if !man.is_some_and(|man| man.carries) {
            laptop(&mut out.solid, &at, works || asks, self.time);
        }
        self.lamp(out, sight, (x, z), works);
        let Some((worker, man)) = held else {
            return;
        };
        let held_cup = pose(man, worker, self.time).cup;
        if worker.state == State::Done && seated && !tall && !held_cup {
            people::cup(&mut out.solid, &at.moved(10.0, 10.4, 17.0));
        }
        steps(&mut out.solid, &at, worker, man);
        self.man(out, sight, worker, man);
        self.helpers(out, (x, z), worker);
        notes(&mut out.solid, &at, worker, man);
    }

    /// What a desk of the white office has that moves: the chair as high as whoever sits on it, and the picture on
    /// the terminal.
    fn seat(&self, out: &mut Out, at: &Place, sits: Option<(&Worker, &Man)>, on: bool) {
        let member = sits.and_then(|(worker, _)| self.staff.get(Who::lead(worker.id)));
        let high = member.map_or(persons::SEAT, |member| member.seat());
        persons::chair(&mut out.solid, &at.moved(0.0, 0.0, SEAT), high);
        if on {
            persons::terminal(&mut out.solid, at, self.time);
        }
    }

    fn lamp(&self, out: &mut Out, sight: &Sight, (x, z): (f32, f32), on: bool) {
        self.style.lamp_head(&mut out.solid, x, z, on);
        if !on {
            return;
        }
        let bright = if self.day { 0.47 } else { 2.6 };
        let light = times(self.style.lamp(), bright);
        out.lamps.push(([x + 8.0, 22.0, z + 22.0], light, 92.0));
        let glow = if self.day { 0.3 } else { 0.8 };
        let middle = self.style.lamp_glow(x, z);
        let at = Place::facing(middle, sight.right, sight.up, sight.back);
        let size = [-17.0, -17.0, 0.0, 34.0, 34.0, 0.0];
        out.clear.glow(&at, size, self.style.glow(), glow);
    }

    /// The lights that are always on.
    fn lights(&self, out: &mut Out, sight: &Sight) {
        let by = |(day, night): (f32, f32)| if self.day { day } else { night };
        for lamp in &self.shell.lights.lamps {
            let light = times(lamp.color, by(lamp.bright));
            out.lamps.push((lamp.at, light, lamp.reach));
        }
        for glow in &self.shell.lights.glows {
            let at = Place::facing(glow.at, sight.right, sight.up, sight.back);
            let (half, strength) = (glow.size, by(glow.strength));
            let size = [-half, -half, 0.0, half * 2.0, half * 2.0, 0.0];
            out.clear.glow(&at, size, glow.color, strength);
        }
    }

    fn man(&self, out: &mut Out, sight: &Sight, worker: &Worker, man: &Man) {
        let near = (man.walk.x - self.camera.x).hypot(man.walk.z - self.camera.z) < TOO_NEAR;
        if near && self.camera.inside > 0.5 {
            return;
        }
        let pose = pose(man, worker, self.time);
        let who = Who::lead(worker.id);
        let member = self.staff.get(who).filter(|_| self.style.people());
        // A person sits with the feet on the floor, a little figure on its stool.
        let (up, high) = match member {
            Some(member) if man.seated => (0.0, member.top(true) + 2.0),
            Some(member) => (man.up(), member.top(false) + 2.0),
            None => (man.up(), 16.0),
        };
        // Whoever stretches stays on the chair.
        let party = man.party.filter(|_| man.stretch.is_none());
        let hop = party.map_or(0.0, |t| (t * 7.0).sin().abs() * 5.0);
        let at = Place::HERE.moved(man.walk.x, up + hop, man.walk.z);
        let over = [man.walk.x, up + high, man.walk.z];
        let body = self.struck(out, at.turned(man.walk.heading), who, over);
        if let Some(member) = member {
            persons::person(&mut out.flesh, member, &self.staff.cup, &body);
        } else if !self.style.people() {
            people::person(&mut out.solid, body, worker.kind, &pose);
            if man.carries {
                people::laptop(&mut out.solid, &body);
            }
        }
        if pose.doing == Doing::Sleeps && self.lively {
            for i in 0..2u8 {
                let part = (self.time * 0.35 + f32::from(i) / 2.0 + man.beat()).fract();
                let up = [
                    man.walk.x + 8.0 + part * 8.0,
                    22.0 + part * 14.0,
                    man.walk.z + 5.0,
                ];
                let at = Place::facing(up, sight.right, sight.up, sight.back);
                snore(&mut out.clear, &at.sized(0.7 + part * 0.5), 1.0 - part);
            }
        }
        if let Some(age) = man.party.filter(|t| *t < PARTY) {
            confetti(&mut out.clear, [man.walk.x, 24.0, man.walk.z + 4.0], age);
        }
    }

    /// How somebody stands who was just hit: pressed flat, then wobbling under stars.
    fn struck(&self, out: &mut Out, body: Place, who: Who, over: V3) -> Place {
        let Some(age) = self.crew.hit(who).filter(|_| !self.calm) else {
            return body;
        };
        let left = 1.0 - age / DIZZY;
        let flat = 1.0 - 0.45 * (1.0 - age / 0.3).max(0.0);
        stars(&mut out.clear, over, age);
        body.leaning((age * 17.0).sin() * 0.3 * left).pressed(flat)
    }

    /// The helpers and the one they work for stand round one table, smaller than it.
    fn helpers(&self, out: &mut Out, (x, z): (f32, f32), worker: &Worker) {
        if worker.helpers.is_empty() {
            return;
        }
        let table = Place::HERE.moved(x, 0.8, z + TABLE).sized(1.15);
        self.style
            .bench(&mut out.solid, &table.moved(0.0, 0.0, -8.5 * 1.15));
        for (i, (helper, (who, stand))) in worker
            .helpers
            .iter()
            .zip(self.crew.helpers(worker, (x, z)))
            .enumerate()
        {
            if self.style.people() {
                self.aide(out, who, &stand, i % 2 == 0);
                continue;
            }
            let at = Place::HERE.moved(stand.x, 0.8, stand.z).turned(stand.looks);
            let body = self.struck(out, at.sized(0.7), who, at.point(0.0, 11.0, 0.0));
            let types = i % 2 == 0;
            let out = &mut out.solid;
            if types {
                notebook(out, &at.moved(0.0, 5.3, 8.0));
            }
            let pose = Pose {
                doing: if types { Doing::Types } else { Doing::Talks },
                walks: stand.walks,
                time: self.time + i as f32 * 2.3 + 1.1,
                ..Pose::default()
            };
            people::person(out, body, helper.kind, &pose);
        }
    }

    /// A helper of the white office, with its small computer on the table while it stands there.
    fn aide(&self, out: &mut Out, who: Who, stand: &Stand, types: bool) {
        let Some(member) = self.staff.get(who) else {
            return;
        };
        let at = Place::HERE.moved(stand.x, 0.0, stand.z).turned(stand.looks);
        let over = at.point(0.0, member.top(false) + 2.0, 0.0);
        let body = self.struck(out, at, who, over);
        if types && !stand.walks && self.crew.review.is_none() {
            notebook(&mut out.solid, &at.moved(0.0, 14.7, 6.6));
        }
        persons::person(&mut out.flesh, member, &self.staff.cup, &body);
    }

    fn corridor(&self, out: &mut Out) {
        let hall = if self.day { 0.2 } else { 1.7 };
        let mut x = 91.0;
        while x < self.plan.width {
            let light = times(self.style.lamp(), hall);
            out.lamps.push(([x, 30.0, 78.0], light, 100.0));
            x += 182.0;
        }
        if self.lively {
            for i in 0..3u8 {
                let part = (self.time * 0.5 + f32::from(i) / 3.0).fract();
                let sway = (part * 6.0 + f32::from(i)).sin() * 2.0;
                let at = Place::HERE
                    .moved(self.plan.cart + 7.0 + sway, 18.0 + part * 16.0, 77.0)
                    .turned(part * 3.0);
                let size = [-1.0, -1.0, -1.0, 2.0, 2.0, 2.0];
                out.clear.clear(&at, size, 0xff_ffff, 0.4 * (1.0 - part));
            }
        }
    }
}

/// The laptop. Its screen looks at the worker, with lines that come in while it types.
fn laptop(out: &mut Blocks, at: &Place, open: bool, time: f32) {
    if open {
        let at = at.moved(0.0, 10.4, 11.0);
        out.solid(&at, [-6.5, 0.0, 0.0, 13.0, 0.7, 7.0], METAL);
        out.solid(&at, [-6.0, 0.5, 6.4, 12.0, 5.6, 0.8], METAL);
        out.solid(&at, [-1.0, 2.4, 7.2, 2.0, 2.0, 0.3], 0xcf_f7e6);
        for row in 0..3u8 {
            let z = 1.0 + f32::from(row) * 1.5;
            out.solid(&at, [-5.4, 0.7, z, 10.8, 0.2, 1.1], 0x33_3a41);
        }
        out.lit(&at, [-5.5, 1.0, 6.3, 11.0, 4.7, 0.12], 0x10_1b18);
        let page = (time * 1.4).floor();
        for row in 0..5u8 {
            let long = 2.0 + chance(page - f32::from(row)) * 6.6;
            let color = [0x5f_e0b0, 0x8f_b7ff, 0xf2_c14e][usize::from(row) % 3];
            let up = 1.5 + f32::from(row) * 0.85;
            out.lit(&at, [4.9 - long, up, 6.2, long, 0.36, 0.1], color);
        }
    } else {
        out.solid(at, [-6.5, 10.4, 12.0, 13.0, 1.2, 8.0], METAL);
    }
}

/// The steps left stand in crates beside the desk; the done ones are green boxes on the shelf.
fn steps(out: &mut Blocks, at: &Place, worker: &Worker, man: &Man) {
    let left = worker.total.saturating_sub(worker.done).min(STACK);
    for i in 0..left {
        let (column, up) = ((i / 3) as f32, (i % 3) as f32);
        let odd = (chance(i as f32 + man.beat()) - 0.5) * 0.3;
        let place = at.moved(-29.0 - column * 7.0, up * 6.0 + 0.4, 16.0);
        people::step_box(out, &place.turned(odd), false);
    }
    let done = worker.done.min(SHELF);
    for i in 0..done {
        let shelf = (-15.0 + i as f32 * 7.4, 29.2, 4.0);
        let flies = man.flight.filter(|_| i + 1 == done);
        let place = match flies {
            Some(age) => {
                let part = age / FLIGHT;
                let to = spring(part);
                at.moved(
                    -30.0 + (shelf.0 + 30.0) * to,
                    shelf.1 * to + (part * std::f32::consts::PI).sin() * 15.0,
                    16.0 + (shelf.2 - 16.0) * to,
                )
                .turned((1.0 - part) * 4.0)
            }
            None => at.moved(shelf.0, shelf.1, shelf.2),
        };
        people::step_box(out, &place.sized(0.95), true);
    }
}

/// A small computer on the table of a huddle.
pub fn notebook(out: &mut Blocks, at: &Place) {
    out.solid(at, [-3.2, 0.0, -1.4, 6.4, 0.5, 3.6], METAL);
    out.solid(at, [-3.2, 0.4, 2.0, 6.4, 3.8, 0.5], METAL);
    out.lit(at, [-2.8, 0.8, 1.9, 5.6, 3.0, 0.1], 0x7f_d8c0);
}

/// The notes it added hang under its shelf. The newest is written in its hands first and then flies up there.
fn notes(out: &mut Blocks, at: &Place, worker: &Worker, man: &Man) {
    const PAPER: [u32; 4] = [0xff_dd6b, 0xff_a8b8, 0x9f_e0a8, 0x9c_cdf5];
    let shown = worker.notes.min(NOTES);
    for i in 0..shown {
        // The oldest gives way once the edge is full.
        let which = worker.notes - shown + i;
        let paper = PAPER[which % PAPER.len()];
        let hangs = [-15.0 + i as f32 * 6.0, 23.4, 7.3];
        let new = man.note.filter(|_| i + 1 == shown);
        let Some(age) = new else {
            sheet(out, &at.moved(hangs[0], hangs[1], hangs[2]), paper, 1.0);
            continue;
        };
        let hands = [
            man.walk.x - at.point(0.0, 0.0, 0.0)[0],
            17.0,
            man.walk.z - at.point(0.0, 0.0, 0.0)[2] + 8.5,
        ];
        if age < WRITES {
            let part = age / WRITES;
            let shakes = (age * 26.0).sin() * 0.05;
            let place = at.moved(hands[0], hands[1], hands[2]).leaning(shakes);
            sheet(out, &place.sized(1.25), paper, part);
        } else {
            let part = (age - WRITES) / (NOTE - WRITES);
            let to = spring(part);
            let way = |i: usize| hands[i] + (hangs[i] - hands[i]) * to;
            let arc = (part * std::f32::consts::PI).sin() * 7.0;
            let place = at.moved(way(0), way(1) + arc, way(2) + arc * 0.6);
            let place = place.turned((1.0 - to) * 5.0);
            sheet(out, &place.sized(1.0 + (1.0 - part) * 0.25), paper, 1.0);
        }
    }
}

/// One sticky note with `written` of its three lines.
fn sheet(out: &mut Blocks, at: &Place, paper: u32, written: f32) {
    out.solid(at, [-2.5, 0.0, 0.0, 5.0, 5.0, 0.3], paper);
    for line in 0..3u8 {
        let part = (written * 3.0 - f32::from(line)).clamp(0.0, 1.0);
        if part > 0.0 {
            let up = 3.5 - f32::from(line) * 1.2;
            out.solid(at, [-1.8, up, 0.3, 3.6 * part, 0.4, 0.1], 0x4a_4038);
        }
    }
}

/// Three little stars that go round a dizzy head, and the sheets of paper the blow sent up.
fn stars(out: &mut Blocks, over: V3, age: f32) {
    let fade = ((DIZZY - age) * 3.0).min(1.0) * 0.99;
    for i in 0..3u8 {
        let round = age * 6.0 + f32::from(i) * std::f32::consts::TAU / 3.0;
        let at = Place::HERE
            .moved(over[0], over[1], over[2])
            .turned(round)
            .moved(8.5, (round * 1.5).sin(), 0.0);
        for size in [
            [-1.4, -0.45, -0.45, 2.8, 0.9, 0.9],
            [-0.45, -1.4, -0.45, 0.9, 2.8, 0.9],
        ] {
            out.clear(&at, size, 0xff_d95a, fade);
        }
    }
    for i in 0..7u8 {
        let n = f32::from(i);
        let across = (chance(n * 5.0) - 0.5) * 34.0 * age;
        let ahead = (chance(n * 9.0) - 0.2) * 22.0 * age;
        let up = (18.0 + chance(n * 2.0) * 16.0) * age - 22.0 * age * age;
        let at = Place::HERE
            .moved(
                over[0] + across,
                (over[1] - 6.0 + up).max(0.8),
                over[2] + 6.0 + ahead,
            )
            .turned(age * 4.0 + n)
            .nodding(age * 5.0 + n);
        out.clear(&at, [-1.5, 0.0, -2.0, 3.0, 0.15, 4.0], 0xf6_efe2, fade);
    }
}

fn snore(out: &mut Blocks, at: &Place, alpha: f32) {
    for size in [
        [-2.0, 1.0, 0.0, 4.0, 1.0, 0.1],
        [0.0, 0.0, 0.0, 1.0, 1.0, 0.1],
        [-1.0, -1.0, 0.0, 1.0, 1.0, 0.1],
        [-2.0, -2.0, 0.0, 4.0, 1.0, 0.1],
    ] {
        out.clear(at, size, 0xf0_f0fa, alpha);
    }
}

fn confetti(out: &mut Blocks, from: V3, age: f32) {
    const COLORS: [u32; 5] = [0x34_d399, 0x72_b4ff, 0xff_a54f, 0xff_9fb2, 0xc4_b5fd];
    for i in 0..24u8 {
        let n = f32::from(i);
        let across = (chance(n) - 0.5) * 50.0 * age;
        let ahead = (chance(n * 7.0) - 0.3) * 34.0 * age;
        let up = (26.0 + chance(n * 3.0) * 34.0) * age - 39.0 * age * age;
        let at = Place::HERE
            .moved(from[0] + across, (from[1] + up).max(1.0), from[2] + ahead)
            .turned(age * 5.0 + n)
            .nodding(age * 4.0);
        let color = COLORS[usize::from(i) % COLORS.len()];
        let fade = ((PARTY - age) * 2.0).min(1.0);
        out.clear(
            &at,
            [-0.85, -0.85, -0.85, 1.7, 1.7, 1.7],
            color,
            fade * 0.99,
        );
    }
}
