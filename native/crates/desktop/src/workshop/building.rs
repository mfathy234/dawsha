//! The building: two rows of rooms with a corridor between them, as many as there are projects at work.

use super::blocks::{chance, mix, Blocks, Place, Size};
use super::facts::Room;

/// One room and the wall beside it.
const ROOM: f32 = 182.0;
/// Where the lower row starts, and where the building ends.
const LOWER: f32 = 86.0;
pub const DEPTH: f32 = 148.0;
/// The two desks of a room, from its left.
pub const DESK_X: [f32; 2] = [54.0, 128.0];
/// The free way between them.
pub const AISLE: f32 = 88.0;
pub const CORRIDOR: f32 = 72.0;
const CUT: u32 = 0xb9_8e68;
const FRAME: u32 = 0x4a_3a30;
const LOW_WALL: u32 = 0x7a_5d48;
/// The colours that are wood wherever they stand.
const WOOD: [u32; 14] = [
    CUT, 0x6e_4a34, 0xa8_7a50, 0xb9_8352, 0x7e_5334, 0xc0_8a58, 0x8a_5b38, 0x74_492b, 0x4b_3122,
    0x5b_3d2b, 0xd2_9c68, 0x8a_5d37, LOW_WALL, FRAME,
];
const LOUNGE: u32 = 0x4c_6242;

/// A place in the building for one room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub z: f32,
    pub upper: bool,
    /// Which room of the list stands here; None is the lounge.
    pub room: Option<usize>,
}

/// Where everything stands.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub width: f32,
    pub spots: Vec<Spot>,
    pub cushion: (f32, f32),
    pub cart: f32,
    /// What cannot be walked through: left, back, right and front.
    pub solid: Vec<[f32; 4]>,
}

impl Plan {
    pub fn new(rooms: usize) -> Self {
        let columns = rooms.div_ceil(2).max(1);
        let spots: Vec<Spot> = (0..columns * 2)
            .map(|at| Spot {
                x: 2.0 + ROOM * (at % columns) as f32,
                z: if at < columns { 0.0 } else { LOWER },
                upper: at < columns,
                room: (at < rooms).then_some(at),
            })
            .collect();
        let width = ROOM * columns as f32;
        // Between two rooms, or aside when there is one: never in front of a door.
        let cart = if columns > 1 {
            ROOM * (columns / 2) as f32 - 10.0
        } else {
            134.0
        };
        let cushion = if columns > 1 { width - 47.0 } else { 26.0 };
        let mut plan = Self {
            width,
            spots,
            cushion: (cushion, 78.0),
            cart,
            solid: Vec::new(),
        };
        plan.solid = plan.walls();
        plan
    }

    fn walls(&self) -> Vec<[f32; 4]> {
        let mut solid = vec![[self.cart, 72.0, self.cart + 24.0, 82.0]];
        for spot in &self.spots {
            let (x, z) = (spot.x, spot.z);
            if spot.room.is_some() {
                solid.extend(DESK_X.map(|d| [x + d - 34.0, z, x + d + 22.0, z + 22.0]));
            } else {
                solid.push([x + 60.0, z + 20.0, x + 122.0, z + 36.0]);
            }
            solid.push([x + 162.0, z, x + 172.0, z + 14.0]);
            solid.push([x, z, x + 20.0, z + 9.0]);
            let wall = if spot.upper { 60.0 } else { LOWER - 2.0 };
            solid.push([x - 2.0, wall, x + 77.0, wall + 2.0]);
            solid.push([x + 103.0, wall, x + ROOM - 2.0, wall + 2.0]);
            solid.push([x - 3.0, z, x - 1.0, z + 62.0]);
        }
        solid
    }

    /// Whether a person can stand here.
    pub fn is_free(&self, x: f32, z: f32) -> bool {
        const GAP: f32 = 3.0;
        x > 5.0
            && x < self.width - 5.0
            && z > 5.0
            && z < DEPTH - 6.0
            && !self.solid.iter().any(|[left, back, right, front]| {
                x > left - GAP && x < right + GAP && z > back - GAP && z < front + GAP
            })
    }

    /// Where a desk stands: its middle and the wall behind it.
    pub fn desk(&self, room: usize, desk: usize) -> Option<(f32, f32)> {
        let spot = self.spots.iter().find(|spot| spot.room == Some(room))?;
        Some((spot.x + DESK_X[desk.min(1)], spot.z))
    }

    /// The way from the corridor to the seat of a desk.
    pub fn way_in(&self, room: usize, desk: usize) -> Option<[(f32, f32); 3]> {
        let spot = self.spots.iter().find(|spot| spot.room == Some(room))?;
        let aisle = spot.x + AISLE;
        let seat = spot.z + 5.0;
        Some([
            (aisle, CORRIDOR),
            (aisle, seat),
            (spot.x + DESK_X[desk.min(1)], seat),
        ])
    }
}

/// The blocks that never move. The outer walls are apart, so the near ones can be left out.
#[derive(Debug, Clone, Default)]
pub struct Shell {
    pub solid: Blocks,
    pub glass: Blocks,
    pub left: Blocks,
    pub right: Blocks,
    /// Only for whoever walks inside: it would hide the rooms from outside.
    pub front: Blocks,
}

struct Mason {
    out: Blocks,
    glass: Blocks,
}

impl Mason {
    fn put(&mut self, size: Size, color: u32) {
        if WOOD.contains(&color) {
            self.out.wood(&Place::HERE, size, color);
        } else {
            self.out.solid(&Place::HERE, size, color);
        }
    }

    fn all(&mut self, blocks: &[(Size, u32)]) {
        for (size, color) in blocks {
            self.put(*size, *color);
        }
    }

    fn boards(&mut self, x: f32, z: f32, wide: f32) {
        for row in 0..13u8 {
            let down = f32::from(row) * 5.0;
            let deep = (62.0 - down).min(4.8);
            let mut from = x - (f32::from(row) * 37.0) % 64.0;
            while from < x + wide {
                let (start, end) = (from.max(x), (from + 63.7).min(x + wide));
                if end > start {
                    let shade = chance(from * 3.1 + f32::from(row) * 17.0 + z);
                    let color = mix(0xa5_734e, 0x8e_5f3e, shade);
                    let board = [start, 0.0, z + down, end - start, 0.3, deep];
                    self.out.wood(&Place::HERE, board, color);
                }
                from += 64.0;
            }
        }
    }

    fn back_wall(&mut self, x: f32, color: u32) {
        self.all(&[
            ([x - 2.0, 0.0, -3.0, ROOM, 40.0, 3.0], color),
            ([x - 2.0, 0.0, -0.2, ROOM, 12.0, 0.8], 0x6e_4a34),
            ([x - 2.0, 12.0, -0.2, ROOM, 1.0, 1.3], 0xa8_7a50),
            ([x - 2.0, 40.0, -3.4, ROOM, 1.4, 4.0], CUT),
        ]);
        for at in 0..19u8 {
            let along = x + 4.0 + f32::from(at) * 9.0;
            self.put([along, 1.0, 0.5, 0.5, 11.0, 0.3], 0x5a_3b29);
        }
    }

    fn window(&mut self, x: f32, day: bool) {
        let wood = 0xa8_7a50;
        self.all(&[
            ([x - 1.0, 15.0, -0.4, 28.0, 1.4, 2.6], wood),
            ([x - 1.0, 34.0, -0.4, 28.0, 1.4, 1.6], wood),
            ([x - 1.0, 15.0, -0.4, 1.4, 20.0, 1.6], wood),
            ([x + 25.6, 15.0, -0.4, 1.4, 20.0, 1.6], wood),
            ([x + 12.3, 15.0, -0.2, 1.2, 20.0, 1.0], wood),
        ]);
        let here = &Place::HERE;
        let mut pane = |size: Size, color| self.out.lit(here, size, color);
        if day {
            pane([x, 16.0, -0.1, 26.0, 18.0, 0.2], 0xa9_d3ec);
            pane([x + 4.0, 27.0, 0.0, 9.0, 2.4, 0.3], 0xff_ffff);
            pane([x + 6.0, 29.0, 0.0, 5.0, 1.6, 0.3], 0xff_ffff);
            pane([x, 16.0, 0.0, 26.0, 5.0, 0.3], 0x8d_b88a);
        } else {
            pane([x, 16.0, -0.1, 26.0, 18.0, 0.2], 0x1b_2c4f);
            pane([x + 17.0, 26.0, 0.0, 5.0, 5.0, 0.3], 0xf7_ebc0);
            for (along, up) in [(4.0, 28.0), (9.0, 23.0), (15.0, 20.0)] {
                pane([x + along, up, 0.0, 1.0, 1.0, 0.3], 0xc9_d6f2);
            }
        }
    }

    /// The lower rooms look onto the corridor through glass, so they never hide the upper ones.
    fn glass_wall(&mut self, x: f32, z: f32, color: u32) {
        for (from, wide) in [(x - 2.0, 80.0), (x + 102.0, 76.0)] {
            self.all(&[
                ([from, 0.0, z - 2.0, wide, 9.0, 2.0], color),
                ([from, 9.0, z - 2.4, wide, 1.0, 2.8], CUT),
                ([from, 37.0, z - 1.8, wide, 1.2, 1.6], FRAME),
            ]);
            for post in 0..3u8 {
                let along = from + f32::from(post) * wide / 2.0 - 0.6;
                self.put([along, 10.0, z - 1.6, 1.2, 27.0, 1.2], FRAME);
            }
            let pane = [from, 10.0, z - 1.3, wide, 27.0, 0.6];
            self.glass.clear(&Place::HERE, pane, 0xcf_e9f5, 0.1);
        }
    }

    fn rug(&mut self, x: f32, z: f32, rug: u32) {
        let line = mix(rug, 0xf4_ddb8, 0.4);
        self.all(&[
            (
                [x - 30.0, 0.3, z + 15.0, 60.0, 0.3, 42.0],
                mix(rug, 0, 0.25),
            ),
            ([x - 28.6, 0.5, z + 16.4, 57.2, 0.25, 39.2], rug),
            ([x - 26.0, 0.7, z + 19.0, 52.0, 0.1, 34.0], line),
            ([x - 25.0, 0.75, z + 20.0, 50.0, 0.1, 32.0], rug),
        ]);
    }

    fn desk(&mut self, x: f32, z: f32, upper: bool, rug: u32) {
        self.rug(x, z, rug);
        let (from, high) = if upper { (24.0, 4.0) } else { (0.0, 28.0) };
        self.all(&[
            ([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], 0xb9_8352),
            ([x - 17.0, from, z + 1.4, 1.2, high, 1.4], 0x7e_5334),
            ([x + 15.8, from, z + 1.4, 1.2, high, 1.4], 0x7e_5334),
            ([x - 6.0, 0.3, z + 1.0, 12.0, 8.6, 8.0], 0x5a_4636),
            ([x - 6.5, 8.4, z + 0.6, 13.0, 1.0, 8.8], rug),
            ([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], 0xc0_8a58),
            ([x - 21.0, 1.0, z + 11.0, 42.0, 8.0, 10.0], 0x8a_5b38),
            ([x - 19.0, 2.4, z + 21.0, 18.0, 5.4, 0.4], 0x74_492b),
            ([x + 1.0, 2.4, z + 21.0, 18.0, 5.4, 0.4], 0x74_492b),
            ([x - 11.5, 4.8, z + 21.4, 3.0, 1.0, 0.6], 0xd9_a441),
            ([x + 8.5, 4.8, z + 21.4, 3.0, 1.0, 0.6], 0xd9_a441),
            ([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], 0xf3_eadb),
            ([x + 16.0, 10.4, z + 13.0, 4.0, 0.6, 4.0], 0x33_383d),
            ([x + 17.6, 11.0, z + 14.6, 0.8, 7.0, 0.8], 0x33_383d),
        ]);
        self.chair(x, z, rug);
        self.things(x, z);
    }

    fn chair(&mut self, x: f32, z: f32, cloth: u32) {
        let dark = mix(cloth, 0x1a_1414, 0.35);
        self.all(&[
            ([x - 5.6, 11.5, z + 0.7, 11.2, 10.5, 1.3], cloth),
            (
                [x - 4.6, 12.6, z + 1.9, 9.2, 8.0, 0.4],
                mix(cloth, 0xff_ffff, 0.14),
            ),
            ([x - 1.0, 8.6, z + 0.5, 2.0, 4.0, 0.8], 0x33_383d),
            ([x - 9.4, 13.0, z + 3.0, 1.6, 0.9, 6.0], dark),
            ([x + 7.8, 13.0, z + 3.0, 1.6, 0.9, 6.0], dark),
            ([x - 9.0, 9.0, z + 5.4, 0.8, 4.0, 1.0], 0x33_383d),
            ([x + 8.2, 9.0, z + 5.4, 0.8, 4.0, 1.0], 0x33_383d),
        ]);
    }

    /// What lies on a desk: pens, a mouse, notes and a little cactus.
    fn things(&mut self, x: f32, z: f32) {
        self.all(&[
            ([x - 12.4, 10.4, z + 12.4, 2.4, 2.8, 2.4], 0x3f_6f8f),
            ([x - 12.0, 12.6, z + 12.9, 0.4, 2.6, 0.4], 0xf2_c14e),
            ([x - 11.2, 12.6, z + 13.4, 0.4, 2.1, 0.4], 0xe0_4b3c),
            ([x - 11.0, 12.6, z + 12.6, 0.4, 2.9, 0.4], 0x5f_c08f),
            ([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], 0x2c_3238),
            ([x - 19.4, 10.8, z + 14.0, 4.4, 0.1, 0.4], 0x9a_9184),
            ([x - 19.4, 10.8, z + 15.2, 3.6, 0.1, 0.4], 0x9a_9184),
            ([x - 19.4, 10.8, z + 16.4, 4.0, 0.1, 0.4], 0x9a_9184),
            ([x - 13.4, 10.4, z + 17.4, 3.0, 0.3, 3.0], 0xff_d966),
            ([x + 11.6, 10.4, z + 12.0, 2.4, 2.0, 2.4], 0xc4_6a44),
            ([x + 12.0, 12.2, z + 12.4, 1.6, 2.6, 1.6], 0x4b_9159),
            ([x + 13.4, 13.0, z + 12.9, 0.9, 1.2, 0.7], 0x4b_9159),
        ]);
    }

    /// A picture of hills in a frame.
    fn painting(&mut self, x: f32) {
        self.all(&[
            ([x, 17.0, -0.1, 12.0, 10.0, 0.8], 0x5b_3d2b),
            ([x + 0.9, 17.9, 0.5, 10.2, 8.2, 0.4], 0xf0_d9a8),
            ([x + 0.9, 17.9, 0.7, 10.2, 2.6, 0.4], 0x5e_8f6a),
            ([x + 5.0, 20.5, 0.7, 4.6, 1.6, 0.4], 0x7f_a97c),
            ([x + 2.0, 22.6, 0.7, 2.0, 2.0, 0.4], 0xe8_7f4a),
        ]);
    }

    fn plant(&mut self, x: f32, z: f32) {
        self.put([x - 4.0, 0.0, z - 4.0, 8.0, 7.0, 8.0], 0xc4_6a44);
        self.put([x - 4.6, 6.0, z - 4.6, 9.2, 1.6, 9.2], 0xd9_8560);
        let leaves: [Size; 5] = [
            [-1.0, 7.0, -1.0, 2.0, 17.0, 2.0],
            [-5.0, 11.0, -2.0, 4.0, 8.0, 4.0],
            [1.0, 13.0, -2.0, 5.0, 9.0, 4.0],
            [-3.0, 15.0, 1.0, 5.0, 7.0, 4.0],
            [-2.0, 20.0, -3.0, 5.0, 6.0, 5.0],
        ];
        for (at, [a, b, c, w, h, d]) in leaves.into_iter().enumerate() {
            let color = [0x37_784a, 0x4b_9159][at % 2];
            self.put([x + a, b, z + c, w, h, d], color);
        }
    }

    fn books(&mut self, x: f32, z: f32, seed: f32) {
        const SPINES: [u32; 5] = [0xc7_583f, 0xd9_a441, 0x4c_8c86, 0x8a_6bb3, 0xd8_cdb8];
        self.all(&[
            ([x + 2.0, 0.0, z + 1.0, 17.0, 29.0, 1.0], 0x4b_3122),
            ([x + 2.0, 0.0, z + 1.0, 1.4, 29.0, 8.0], 0x5b_3d2b),
            ([x + 17.6, 0.0, z + 1.0, 1.4, 29.0, 8.0], 0x5b_3d2b),
        ]);
        for shelf in 0..4u8 {
            let up = f32::from(shelf) * 9.2;
            self.put([x + 2.0, up, z + 1.0, 17.0, 1.2, 8.0], 0x6e_4a34);
            for book in (0..6u8).filter(|_| shelf < 3) {
                let odd = chance(f32::from(book) + f32::from(shelf) * 7.0 + seed);
                let color = SPINES[usize::from(book * 2 + shelf) % 5];
                let along = x + 4.0 + f32::from(book) * 2.2;
                self.put([along, up + 1.2, z + 2.4, 1.9, 5.0 + odd * 2.4, 5.0], color);
            }
        }
    }

    /// The room nobody works in: a sofa and a table.
    fn lounge(&mut self, x: f32, z: f32) {
        self.rug(x + 91.0, z, 0x6d_8560);
        self.all(&[
            ([x + 62.0, 2.0, z + 20.0, 58.0, 6.0, 14.0], 0xb5_6a4a),
            ([x + 62.0, 8.0, z + 20.0, 58.0, 8.0, 4.0], 0xa3_5c3f),
            ([x + 60.0, 2.0, z + 20.0, 4.0, 10.0, 15.0], 0xa3_5c3f),
            ([x + 118.0, 2.0, z + 20.0, 4.0, 10.0, 15.0], 0xa3_5c3f),
            ([x + 66.0, 8.0, z + 24.0, 12.0, 6.0, 3.0], 0xe8_c79a),
            ([x + 104.0, 8.0, z + 24.0, 12.0, 6.0, 3.0], 0xe8_c79a),
        ]);
    }

    fn corridor(&mut self, plan: &Plan) {
        let tiles = (plan.width / 11.375).round();
        let mut at = 0.0;
        while at < tiles {
            let colors = [0x6f_7b76, 0x5f_6b66];
            let odd = usize::from(at % 2.0 > 0.5);
            let x = at * 11.375;
            self.put([x, 0.0, 62.0, 11.0, 0.3, 11.7], colors[odd]);
            self.put([x, 0.0, 74.0, 11.0, 0.3, 11.7], colors[1 - odd]);
            at += 1.0;
        }
        let x = plan.cart;
        self.all(&[
            ([x, 9.0, 72.0, 24.0, 1.4, 10.0], 0xd2_9c68),
            ([x + 1.0, 3.0, 73.0, 22.0, 6.0, 8.0], 0x8a_5d37),
            ([x + 2.0, 0.0, 74.0, 3.0, 3.0, 3.0], 0x2a_2a2a),
            ([x + 19.0, 0.0, 74.0, 3.0, 3.0, 3.0], 0x2a_2a2a),
            ([x + 4.0, 10.4, 74.0, 7.0, 6.0, 6.0], 0xd3_d8dc),
            ([x + 11.0, 13.0, 76.0, 2.4, 1.6, 1.6], 0xd3_d8dc),
            ([x + 6.0, 16.4, 75.6, 3.0, 1.2, 3.0], 0x8e_969c),
            ([x + 15.0, 10.4, 74.0, 2.8, 2.8, 2.8], 0xef_e6d6),
            ([x + 19.0, 10.4, 76.0, 2.8, 2.8, 2.8], 0xef_e6d6),
        ]);
        let (x, z) = plan.cushion;
        self.put([x - 13.0, 0.3, z - 8.0, 26.0, 2.4, 15.0], 0x7a_4b6b);
        self.put([x - 11.0, 2.0, z - 6.0, 22.0, 1.6, 11.0], 0xa5_6d92);
    }
}

fn wall_color(color: u32) -> u32 {
    mix(color, 0x4a_332a, 0.3)
}

fn outer(x: f32, upper: u32, lower: u32) -> Blocks {
    let mut out = Blocks::default();
    let here = &Place::HERE;
    out.solid(here, [x, 0.0, -3.0, 3.0, 40.0, 65.0], upper);
    out.solid(here, [x - 0.2, 40.0, -3.4, 3.4, 1.4, 65.4], CUT);
    out.solid(here, [x, 0.0, LOWER, 3.0, 40.0, 63.0], lower);
    out.solid(here, [x - 0.2, 40.0, LOWER - 0.4, 3.4, 1.4, 63.4], CUT);
    out
}

/// Builds everything that stands still.
pub fn shell(plan: &Plan, rooms: &[Room], day: bool) -> Shell {
    let mut mason = Mason {
        out: Blocks::default(),
        glass: Blocks::default(),
    };
    let wide = plan.width;
    let color = |spot: &Spot| {
        let room = spot.room.and_then(|at| rooms.get(at));
        room.map_or(LOUNGE, |room| room.color)
    };
    mason.put([-6.0, -9.0, -8.0, wide + 12.0, 7.0, 164.0], 0x2e_3a33);
    mason.put([-4.0, -2.0, -6.0, wide + 8.0, 2.0, 160.0], 0x5a_463a);
    mason.corridor(plan);
    for (at, spot) in (0u8..).zip(&plan.spots) {
        let (x, z) = (spot.x, spot.z);
        let rug = mix(color(spot), 0xff_ffff, 0.1);
        mason.boards(x - 2.0, z, ROOM - 2.0);
        if spot.upper {
            mason.back_wall(x, wall_color(color(spot)));
            mason.window(x + 78.0, day);
            mason.painting(x + 148.0);
            for (from, long) in [(x - 2.0, 79.0), (x + 103.0, 75.0)] {
                mason.put([from, 0.0, 60.0, long, 7.0, 2.0], LOW_WALL);
                mason.put([from, 7.0, 59.6, long, 1.0, 2.8], CUT);
            }
        } else {
            mason.glass_wall(x, z, wall_color(color(spot)));
        }
        if spot.room.is_some() {
            for desk in DESK_X {
                mason.desk(x + desk, z, spot.upper, rug);
            }
        } else {
            mason.lounge(x, z);
        }
        mason.plant(x + 166.0, z + 9.0);
        mason.books(x, z, f32::from(at));
        if x > 3.0 {
            mason.put([x - 3.0, 0.0, z, 2.0, 9.0, 62.0], LOW_WALL);
            mason.put([x - 3.4, 9.0, z, 2.8, 1.0, 62.0], CUT);
        }
    }
    mason.put([0.0, 0.0, DEPTH - 1.0, wide, 3.0, 2.0], LOW_WALL);
    mason.put([0.0, 3.0, DEPTH - 1.4, wide, 0.8, 2.8], CUT);
    let mut shell = walls_around(mason, plan, &color);
    roof(&mut shell.front, plan, day);
    shell
}

/// What is over the head of whoever walks inside: boards, beams, a skylight along the corridor and hanging lamps.
fn roof(out: &mut Blocks, plan: &Plan, day: bool) {
    let here = &Place::HERE;
    let wide = plan.width + 6.0;
    for (z, deep) in [(-3.0, 65.0), (LOWER, DEPTH + 3.0 - LOWER)] {
        out.ceiling(here, [-3.0, 41.4, z, wide, 1.0, deep], 0xe6_d3b8);
    }
    let sky = if day { 0xbf_e0f3 } else { 0x14_2040 };
    out.lit(here, [-3.0, 42.0, 62.0, wide, 0.4, 24.0], sky);
    for z in [60.6, LOWER - 1.0] {
        out.ceiling(here, [-3.0, 39.4, z, wide, 2.6, 2.4], 0x7e_5334);
    }
    let beams = (plan.width / 30.333).round();
    let mut at = 0.0;
    while at <= beams {
        let x = at * 30.333 - 1.2;
        out.ceiling(here, [x, 39.0, -3.0, 2.4, 2.4, DEPTH + 6.0], 0x8a_5b38);
        at += 1.0;
    }
    let mut x = 91.0;
    while x < plan.width {
        for z in [38.0, 74.0, 122.0] {
            out.ceiling(here, [x - 0.2, 33.0, z - 0.2, 0.4, 7.0, 0.4], 0x2a_2a2a);
            out.ceiling(here, [x - 3.0, 31.0, z - 3.0, 6.0, 2.2, 6.0], 0x2f_4a43);
            out.lit(here, [x - 2.0, 30.6, z - 2.0, 4.0, 0.6, 4.0], 0xff_e2ae);
        }
        x += ROOM;
    }
}

fn walls_around(mason: Mason, plan: &Plan, color: &dyn Fn(&Spot) -> u32) -> Shell {
    let columns = plan.spots.len() / 2;
    let of = |at: usize| plan.spots.get(at).map_or(LOUNGE, |s| wall_color(color(s)));
    let mut right = outer(plan.width, of(columns - 1), of(columns * 2 - 1));
    let mut front = Blocks::default();
    let here = &Place::HERE;
    for spot in plan.spots.iter().filter(|spot| !spot.upper) {
        let size = [spot.x - 2.0, 0.0, DEPTH, ROOM, 40.0, 3.0];
        front.solid(here, size, wall_color(color(spot)));
    }
    front.solid(
        here,
        [-3.0, 40.0, DEPTH - 0.4, plan.width + 6.0, 1.4, 3.8],
        CUT,
    );
    // The corridor's ends: a door at the right, a plain wall at the left.
    let x = plan.width;
    front.solid(here, [-3.0, 0.0, 62.0, 3.0, 40.0, 24.0], 0x59_626b);
    front.solid(here, [x, 0.0, 62.0, 3.0, 40.0, 24.0], 0x59_626b);
    front.solid(here, [x - 0.6, 0.0, 66.0, 1.0, 30.0, 16.0], 0x5b_3d2b);
    front.solid(here, [x - 1.2, 14.0, 79.0, 0.8, 2.0, 1.4], 0xd9_a441);
    let left = outer(-3.0, of(0), of(columns));
    right.0.shrink_to_fit();
    Shell {
        solid: mason.out,
        glass: mason.glass,
        left,
        right,
        front,
    }
}
