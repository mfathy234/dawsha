//! The building: two rows of rooms with a corridor between them, as many as there are projects at work, and the
//! person's own office at its left end.

use super::blocks::{mix, Blocks};
use super::choice::Scenery;
use super::facts::Room;
use super::looks::{Lights, Mason, Style, Wall};
use super::office::{self, OFFICE};
use super::planning;
use super::scenery::{round, Adrift, Sky};
use super::sign::Sign;

/// One room and the wall beside it.
pub const ROOM: f32 = 182.0;
/// Where the lower row starts, and where the building ends.
pub const LOWER: f32 = 86.0;
pub const DEPTH: f32 = 148.0;
/// The two desks of a room, from its left.
pub const DESK_X: [f32; 2] = [54.0, 128.0];
/// The free way between them.
pub const AISLE: f32 = 88.0;
pub const CORRIDOR: f32 = 70.0;
/// How far from the wall behind it a worker sits at a desk.
pub const SEAT: f32 = 5.0;
/// How much nearer to the windows than drawn the cart stands, so there is a way past it.
const ASIDE: f32 = 1.5;

/// A place in the building for one room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub z: f32,
    pub upper: bool,
    /// Which room of the list stands here; None is the lounge or a planning room.
    pub room: Option<usize>,
    /// Which planning room stands here.
    pub board: Option<usize>,
}

/// Where everything stands.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    /// How wide the rooms are together. The office lies left of them, below 0.
    pub width: f32,
    pub spots: Vec<Spot>,
    pub cushion: (f32, f32),
    pub cart: f32,
    /// What cannot be walked through: left, back, right and front.
    pub solid: Vec<[f32; 4]>,
}

impl Plan {
    /// The plan as it is today.
    #[cfg(test)]
    pub fn new(rooms: usize) -> Self {
        Self::styled(rooms, super::looks::style(super::Decor::Today))
    }

    /// The plan with what stands in the way in this look.
    #[cfg(test)]
    pub fn styled(rooms: usize, style: &dyn Style) -> Self {
        Self::with_boards(rooms, 0, style)
    }

    /// The same with `boards` planning rooms. They come first, in the upper row, where a long wall is free.
    pub fn with_boards(rooms: usize, boards: usize, style: &dyn Style) -> Self {
        let columns = (rooms + boards).div_ceil(2).max(boards).max(1);
        let spots: Vec<Spot> = (0..columns * 2)
            .map(|at| Spot {
                x: 2.0 + ROOM * (at % columns) as f32,
                z: if at < columns { 0.0 } else { LOWER },
                upper: at < columns,
                room: at.checked_sub(boards).filter(|room| *room < rooms),
                board: (at < boards).then_some(at),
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
        for spot in &plan.spots {
            // A planning room has no sofa: what a look puts in a lounge is not in its way.
            let seen = Spot {
                room: spot.room.or(spot.board.map(|_| usize::MAX)),
                ..*spot
            };
            style.in_the_way(&seen, &mut plan.solid);
        }
        plan
    }

    /// How wide it is with the office, and where its middle is.
    pub fn whole(&self) -> f32 {
        self.width + OFFICE
    }

    pub fn middle(&self) -> f32 {
        (self.width - OFFICE) / 2.0
    }

    fn walls(&self) -> Vec<[f32; 4]> {
        let mut solid = office::SOLID.to_vec();
        solid.push([self.cart, 76.0, self.cart + 24.0, 83.5]);
        for spot in &self.spots {
            let (x, z) = (spot.x, spot.z);
            if spot.room.is_some() {
                solid.extend(DESK_X.map(|d| [x + d - 34.0, z, x + d + 22.0, z + 22.0]));
            } else if spot.board.is_some() {
                solid.extend(planning::solid(x, z));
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
        const GAP: f32 = 2.0;
        x > 5.0 - OFFICE
            && x < self.width - 5.0
            && z > 5.0
            && z < DEPTH - 6.0
            && !self.solid.iter().any(|[left, back, right, front]| {
                x > left - GAP && x < right + GAP && z > back - GAP && z < front + GAP
            })
    }

    /// The room a place is in. The corridor and the office are no room.
    pub fn spot_at(&self, x: f32, z: f32) -> Option<&Spot> {
        let upper = z < 61.0;
        let mut row = self.spots.iter().filter(|spot| spot.upper == upper);
        row.find(|spot| (upper || z > LOWER - 1.0) && x >= spot.x - 2.0 && x < spot.x + ROOM - 2.0)
    }

    /// The planning room a place is in, if it is in one.
    pub fn board_at(&self, x: f32, z: f32) -> Option<usize> {
        self.spot_at(x, z).and_then(|spot| spot.board)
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
        let seat = spot.z + SEAT;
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
    /// The glass in the roof, there only while the roof is.
    pub roof_glass: Blocks,
    pub left: Blocks,
    pub right: Blocks,
    /// Only for whoever walks inside: it would hide the rooms from outside.
    pub front: Blocks,
    /// The lights that are always on.
    pub lights: Lights,
    /// What moves by itself round the building, and the sky over it when something stands round it.
    pub adrift: Adrift,
    pub sky: Option<Sky>,
}

/// What a building is made of and stands in.
#[derive(Clone, Copy)]
pub struct Made<'a> {
    pub style: &'a dyn Style,
    pub round: Scenery,
    pub day: bool,
}

impl<'a> Made<'a> {
    /// Today's building with nothing round it.
    #[cfg(test)]
    pub fn today(day: bool) -> Self {
        Self {
            style: super::looks::style(super::Decor::Today),
            round: Scenery::None,
            day,
        }
    }

    /// Whether the windows are glass to look through.
    fn open(&self) -> bool {
        self.round != Scenery::None
    }
}

/// Builds everything that stands still.
pub fn shell(plan: &Plan, rooms: &[Room], made: &Made<'_>) -> Shell {
    let style = made.style;
    let mut mason = Mason::new(style.wood());
    let color = |spot: &Spot| {
        let room = spot.room.and_then(|at| rooms.get(at));
        room.map_or(style.lounge_wall(), |room| room.color)
    };
    let from = [-OFFICE, 0.0, 0.0];
    mason.at(from, [0.0; 3], |m| {
        style.base(m, plan.whole(), made.round);
        style.curb(m, plan.whole());
    });
    style.corridor(&mut mason, plan.width);
    mason.at([0.0, 0.0, ASIDE], [0.0; 3], |m| style.cart(m, plan.cart));
    style.cushion(&mut mason, plan.cushion.0, plan.cushion.1);
    let mut lights = Lights::default();
    for (at, spot) in (0u8..).zip(&plan.spots) {
        let wall = Wall {
            x: spot.x,
            z: spot.z,
            color: style.wall(color(spot)),
            room: color(spot),
            open: made.open(),
            day: made.day,
            board: spot.board.is_some(),
        };
        let sign = spot
            .room
            .and_then(|at| rooms.get(at))
            .map(|room| (&*room.sign, room.name.as_str()));
        room(&mut mason, style, spot, &wall, sign, f32::from(at));
        if spot.room.is_none() && spot.board.is_none() {
            style.lounge_lights(spot.x, spot.z, &mut lights);
        }
    }
    office::build(&mut mason, style, &mut lights);
    let mut shell = walls_around(mason, plan, made, &color);
    shell.lights = lights;
    if let Some(land) = round(
        made.round,
        style.ground(),
        (-OFFICE, plan.whole()),
        made.day,
    ) {
        shell.solid.0.extend_from_slice(&land.blocks.0);
        shell.lights.lamps.extend(land.lights.lamps);
        shell.lights.glows.extend(land.lights.glows);
        shell.adrift = land.adrift;
        shell.sky = Some(land.sky);
    }
    shell
}

/// One room: its floor, walls, desks or sofa, and what stands in its corners.
fn room(
    m: &mut Mason,
    style: &dyn Style,
    spot: &Spot,
    wall: &Wall,
    sign: Option<(&Sign, &str)>,
    seed: f32,
) {
    let (x, z) = (spot.x, spot.z);
    let rug = mix(wall.room, 0xff_ffff, 0.1);
    style.floor(m, x - 2.0, z, ROOM - 2.0);
    if spot.upper {
        style.back(m, wall);
        match sign {
            Some((sign, name)) => style.sign(m, sign, name, x, wall.day),
            None if spot.board.is_some() => {}
            None => style.art(m, x + 148.0),
        }
        style.low(m, x - 2.0, 79.0);
        style.low(m, x + 103.0, 75.0);
    } else {
        style.glass_wall(m, wall);
        if let Some((sign, _)) = sign {
            let up = if style.people() { 2.6 } else { 0.0 };
            sign.over_the_door(m, [x + 90.0, up, z - 1.0], style.trim(), wall.day);
        }
    }
    if spot.room.is_some() {
        for desk in DESK_X {
            let at = x + desk;
            style.rug(m, at, z, rug);
            style.shelf(m, at, z, spot.upper, rug);
            style.desk(m, at, z, rug);
            style.lamp_stand(m, at, z);
            style.chair(m, at, z, rug);
            style.things(m, at, z, desk < AISLE);
        }
    } else if spot.board.is_some() {
        planning::furnish(m, style, x, z);
    } else {
        style.rug(m, x + 91.0, z, style.lounge_rug());
        style.lounge(m, x, z);
    }
    style.plant(m, x + 166.0, z + 9.0);
    style.books(m, x, z, seed);
    if x > 3.0 {
        style.divider(m, x, z);
    }
}

/// One outer wall at the side, in blocks of its own.
fn outer(made: &Made<'_>, x: f32, colors: (u32, u32), side: f32) -> Blocks {
    let mut mason = Mason::new(made.style.wood());
    made.style.outer(&mut mason, x, colors, side);
    mason.out
}

fn walls_around(mason: Mason, plan: &Plan, made: &Made<'_>, color: &dyn Fn(&Spot) -> u32) -> Shell {
    let style = made.style;
    let columns = plan.spots.len() / 2;
    let of = |at: usize| {
        let spot = plan.spots.get(at);
        spot.map_or(style.lounge_wall(), |s| style.wall(color(s)))
    };
    let mut right = outer(
        made,
        plan.width,
        (of(columns - 1), of(columns * 2 - 1)),
        1.0,
    );
    let mut front = Mason::new(&[]);
    let paint = style.front_colors();
    for spot in plan.spots.iter().filter(|spot| !spot.upper) {
        let size = [spot.x - 2.0, 0.0, DEPTH, ROOM, 40.0, 3.0];
        front.b(size, style.wall(color(spot)));
    }
    let x = plan.width;
    front.b([-3.0, 40.0, DEPTH - 0.4, x + 6.0, 1.4, 3.8], paint.cap);
    // The corridor's end, with a door. The other end is the office.
    front.b([x, 0.0, 62.0, 3.0, 40.0, 24.0], paint.end);
    front.b([x - 0.6, 0.0, 66.0, 1.0, 30.0, 16.0], paint.door);
    front.b([x - 1.2, 14.0, 79.0, 0.8, 2.0, 1.4], paint.knob);
    style.roof(&mut front, x, made.day, made.open());
    office::front(&mut front, style, made.day, made.open());
    let mut left = Mason::new(style.wood());
    office::end(&mut left, style, made.day);
    right.0.shrink_to_fit();
    Shell {
        solid: mason.out,
        glass: mason.glass,
        roof_glass: front.glass,
        left: left.out,
        right,
        front: front.out,
        ..Shell::default()
    }
}
