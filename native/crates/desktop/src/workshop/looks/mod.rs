//! The looks of the building: the same rooms, desks and ways with other walls, floors, furniture and lamps. Each look
//! says only what it does differently from today's.

mod beach;
mod library;
mod market;
mod mason;
mod office;
mod station;
mod today;
mod tree;

pub use mason::{pick, steps, Mason};

use super::blocks::{mix, Blocks, Place};
use super::building::Spot;
pub use super::building::{DEPTH, LOWER, ROOM};
use super::choice::{Decor, Scenery};
use super::math::V3;
use super::sign::Sign;

/// The colours of what is overhead.
#[derive(Debug, Clone, Copy)]
pub struct Roof {
    pub ceiling: u32,
    pub rail: u32,
    pub beam: u32,
    pub cord: u32,
    pub shade: u32,
    pub bulb: u32,
}

/// The colours of the front wall and the corridor's ends.
#[derive(Debug, Clone, Copy)]
pub struct Front {
    pub cap: u32,
    pub end: u32,
    pub door: u32,
    pub knob: u32,
}

/// A wall of one room.
#[derive(Debug, Clone, Copy)]
pub struct Wall {
    pub x: f32,
    pub z: f32,
    /// The wall's colour, and the room's own.
    pub color: u32,
    pub room: u32,
    /// Whether the window is glass to look through, not a picture of the sky.
    pub open: bool,
    pub day: bool,
    /// A planning board stands before it: nothing reaches from the wall into the room.
    pub board: bool,
}

/// A light that shines on what is near it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    pub at: V3,
    pub color: u32,
    /// How bright by day and by night.
    pub bright: (f32, f32),
    pub reach: f32,
}

/// A soft round glow that faces the eye.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    pub at: V3,
    pub size: f32,
    pub color: u32,
    /// How strong by day and by night.
    pub strength: (f32, f32),
}

/// The lights that stand still.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lights {
    pub lamps: Vec<Lamp>,
    pub glows: Vec<Glow>,
}

/// How a building is made. What a look leaves out is as it is today.
pub trait Style: Sync {
    /// Whether people work here, not the little figures of the other looks.
    fn people(&self) -> bool {
        false
    }
    /// The light of the day: from the sky, from the ground and from the sun, each a colour and how strong.
    fn daylight(&self) -> [(u32, f32); 3] {
        [(0xff_f6e8, 0.78), (0xc9_a77f, 0.78), (0xff_efd2, 1.15)]
    }
    /// The colour of the lamps' light, and of their glow.
    fn lamp(&self) -> u32 {
        today::LAMP
    }
    fn glow(&self) -> u32 {
        0xff_c878
    }
    /// How far under the floor the ground lies.
    fn ground(&self) -> f32 {
        -9.0
    }
    /// The rail and the frame of the sign over a door.
    fn trim(&self) -> u32 {
        0x2b_2622
    }
    /// The name plate on the person's own desk.
    fn plate(&self) -> u32 {
        0x5b_3d2b
    }
    /// How high Mar3y lies on his cushion.
    fn bed(&self) -> f32 {
        3.3
    }
    fn wall(&self, color: u32) -> u32 {
        mix(color, 0x4a_332a, 0.3)
    }
    fn lounge_wall(&self) -> u32 {
        today::LOUNGE
    }
    fn wood(&self) -> &'static [u32] {
        &today::WOOD
    }
    fn roof_colors(&self) -> Roof {
        today::ROOF
    }
    fn front_colors(&self) -> Front {
        today::FRONT
    }
    /// What the building stands on. `round` is what lies round it.
    fn base(&self, m: &mut Mason, wide: f32, _round: Scenery) {
        today::base(m, wide);
    }
    fn floor(&self, m: &mut Mason, x: f32, z: f32, wide: f32) {
        today::floor(m, x, z, wide);
    }
    fn corridor(&self, m: &mut Mason, wide: f32) {
        today::corridor(m, wide);
    }
    fn cart(&self, m: &mut Mason, x: f32) {
        today::cart(m, x);
    }
    fn cushion(&self, m: &mut Mason, x: f32, z: f32) {
        today::cushion(m, x, z);
    }
    /// The back wall of an upper room, with its window.
    fn back(&self, m: &mut Mason, wall: &Wall) {
        today::back(m, wall);
    }
    fn art(&self, m: &mut Mason, x: f32) {
        today::art(m, x);
    }
    /// How far before the back wall the project's sign hangs: clear of what stands against it.
    fn sign_depth(&self) -> f32 {
        0.6
    }
    /// The sign of the project `name` on the back wall of the room that starts at `x`.
    fn sign(&self, m: &mut Mason, sign: &Sign, _name: &str, x: f32, day: bool) {
        sign.on_the_wall(m, (x + 146.0, self.sign_depth()), day);
    }
    /// The low wall between an upper room and the corridor.
    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        today::low(m, from, long);
    }
    /// The wall between a lower room and the corridor: it must not hide the upper rooms.
    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        today::glass_wall(m, wall);
    }
    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        today::divider(m, x, z);
    }
    fn curb(&self, m: &mut Mason, wide: f32) {
        today::curb(m, wide);
    }
    fn rug(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        today::rug(m, x, z, rug);
    }
    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, _rug: u32) {
        today::shelf(m, x, z, upper);
    }
    fn desk(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        today::desk(m, x, z, rug);
    }
    fn chair(&self, m: &mut Mason, x: f32, z: f32, cloth: u32) {
        today::chair(m, x, z, cloth);
    }
    /// What lies on a desk. `aisle` is the desk whose right side is the way in, which stays free.
    fn things(&self, m: &mut Mason, x: f32, z: f32, _aisle: bool) {
        today::things(m, x, z);
    }
    /// The parts of the desk lamp that never change.
    fn lamp_stand(&self, m: &mut Mason, x: f32, z: f32) {
        today::lamp_stand(m, x, z);
    }
    /// The part of the desk lamp that is on while its worker works.
    fn lamp_head(&self, out: &mut Blocks, x: f32, z: f32, on: bool) {
        today::lamp_head(out, x, z, on);
    }
    /// Where the lamp glows.
    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x + 17.0, 18.5, z + 17.0]
    }
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        today::plant(m, x, z);
    }
    fn books(&self, m: &mut Mason, x: f32, z: f32, seed: f32) {
        today::books(m, x, z, seed);
    }
    /// The room nobody works in. Its rug is laid before it.
    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        today::lounge(m, x, z);
    }
    fn lounge_rug(&self) -> u32 {
        0x6d_8560
    }
    /// The lights of the lounge at `x` and `z`.
    fn lounge_lights(&self, _x: f32, _z: f32, _lights: &mut Lights) {}
    /// An outer wall at the side: `side` is -1 at the left and 1 at the right.
    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), _side: f32) {
        today::outer(m, x, upper, lower);
    }
    /// What is overhead for whoever walks inside. `open` leaves the skylight clear.
    fn roof(&self, m: &mut Mason, wide: f32, day: bool, open: bool) {
        today::roof(m, &self.roof_colors(), wide, day, open);
    }
    /// The crate a helper sits at.
    fn bench(&self, out: &mut Blocks, at: &Place) {
        today::bench(out, at, 0xa8_7446, 0xd2_9c68);
    }
    /// What stands in the way of a walk in this look only: left, back, right and front.
    fn in_the_way(&self, _spot: &Spot, _solid: &mut Vec<[f32; 4]>) {}
}

struct Today;

impl Style for Today {}

/// How the building of this look is made.
pub fn style(decor: Decor) -> &'static dyn Style {
    match decor {
        Decor::Today => &Today,
        Decor::Market => &market::Market,
        Decor::Station => &station::Station,
        Decor::Beach => &beach::Beach,
        Decor::Tree => &tree::Tree,
        Decor::Library => &library::Library,
        Decor::Office => &office::Office,
    }
}
