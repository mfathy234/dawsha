//! Space station: white panels, a wide viewport and strips of light.

use super::mason::{pick, steps, Mason};
use super::{Front, Style, Wall, DEPTH, LOWER, ROOM};
use crate::workshop::blocks::{chance, mix, Blocks, Place};
use crate::workshop::building::Spot;
use crate::workshop::math::V3;

const HULL: u32 = 0xe6_eaee;
const PANEL: u32 = 0xd3_d9df;
const RIB: u32 = 0xb9_c1c9;
const STEEL: u32 = 0x8b_949e;
const DARK: u32 = 0x2c_333c;
const CYAN: u32 = 0x7f_e3ff;
const ORANGE: u32 = 0xf0_a04a;
const WALL: u32 = 0xdd_e3e8;
const MAT: u32 = 0x39_414a;

pub struct Station;

/// A mast behind the building with a solar panel that leans by `roll`.
fn solar(m: &mut Mason, x: f32, roll: f32) {
    m.b([x, -5.0, -7.0, 2.0, 60.0, 2.0], 0x9a_a3ad);
    m.at([x + 1.0, 48.0, -6.0], [0.0, 0.0, roll], |m| {
        m.b([-28.0, 0.0, -0.5, 56.0, 16.0, 1.0], 0x1d_3f7a);
        for i in steps(6) {
            m.b([-28.0 + i * 9.6, 0.0, 0.5, 0.6, 16.0, 0.2], 0x4f_7fc8);
        }
        m.b([-28.0, 7.6, 0.5, 56.0, 0.6, 0.2], 0x4f_7fc8);
    });
}

/// The viewport of a back wall: its frame, and space in it unless it is glass.
fn viewport(m: &mut Mason, wx: f32, wall: &Wall) {
    let wide = 54.0;
    m.all(&[
        ([wx - 2.0, 11.0, -0.5, wide + 4.0, 2.0, 2.0], STEEL),
        ([wx - 2.0, 35.0, -0.5, wide + 4.0, 2.0, 2.0], STEEL),
        ([wx - 2.0, 11.0, -0.5, 2.0, 26.0, 2.0], STEEL),
        ([wx + wide, 11.0, -0.5, 2.0, 26.0, 2.0], STEEL),
        ([wx + 17.5, 13.0, -1.6, 1.0, 22.0, 1.0], STEEL),
        ([wx + 35.5, 13.0, -1.6, 1.0, 22.0, 1.0], STEEL),
    ]);
    if wall.open {
        m.clear([wx, 13.0, -1.8, wide, 22.0, 0.4], 0xbf_e6ff, 0.08);
        return;
    }
    m.lit([wx, 13.0, -0.9, wide, 22.0, 0.2], 0x07_0a16);
    for i in steps(16) {
        let along = wx + 2.0 + chance(i * 3.3 + wall.x) * 50.0;
        let up = 14.0 + chance(i * 7.7 + wall.x) * 20.0;
        m.lit([along, up, -0.8, 0.9, 0.9, 0.2], 0xdf_e8ff);
    }
    let planet = [0x2f_6fb0, 0x3f_7fc0, 0x4f_8fcf, 0x6f_a6d8, 0x9f_c6e8];
    for i in steps(5) {
        let band = [
            wx + wide - 22.0 + i * 4.0,
            13.0,
            -0.8,
            22.0 - i * 4.0,
            2.0 + i * 1.6,
            0.3,
        ];
        m.lit(band, pick(planet, i));
    }
}

/// A piece of the sofa, `wide` long.
fn seat(m: &mut Mason, wide: f32) {
    m.b([0.0, 2.0, 0.0, wide, 6.0, 13.0], HULL);
    m.b([0.0, 8.0, 0.0, wide, 8.0, 3.4], HULL);
    m.b([1.0, 8.0, 3.6, wide - 2.0, 1.4, 9.0], ORANGE);
    m.b([0.0, 0.0, 1.0, wide, 2.0, 11.0], STEEL);
}

impl Style for Station {
    fn lamp(&self) -> u32 {
        0xcf_e8ff
    }
    fn glow(&self) -> u32 {
        0xa8_e6ff
    }
    fn bed(&self) -> f32 {
        2.6
    }
    fn wall(&self, color: u32) -> u32 {
        mix(color, 0xdf_e5ea, 0.2)
    }
    fn lounge_wall(&self) -> u32 {
        0x5a_a0a8
    }
    fn wood(&self) -> &'static [u32] {
        &[]
    }
    fn front_colors(&self) -> Front {
        Front {
            cap: RIB,
            end: PANEL,
            door: STEEL,
            knob: ORANGE,
        }
    }

    fn base(&self, m: &mut Mason, wide: f32, _round: crate::workshop::Scenery) {
        m.b([-6.0, -5.0, -8.0, wide + 12.0, 5.0, 164.0], 0xcf_d6dc);
        m.b([6.0, -9.0, 4.0, wide - 12.0, 4.0, 140.0], 0x7d_8791);
        let mut x = 10.0;
        while x + 14.0 <= wide {
            m.lit([x, -3.4, 155.8, 14.0, 1.0, 0.4], CYAN);
            x += 30.0;
        }
        solar(m, 70.0, 0.22);
        solar(m, wide - 70.0, -0.22);
        let middle = wide / 2.0;
        m.b([middle - 1.0, -5.0, -7.0, 2.0, 50.0, 2.0], 0x9a_a3ad);
        m.at([middle, 47.0, -6.0], [0.0, -0.5, 0.0], |m| {
            m.tp([-9.0, 0.0, -9.0, 18.0, 3.0, 18.0], PANEL, [0.3, 0.3]);
            m.b([-0.5, -6.0, -0.5, 1.0, 6.0, 1.0], STEEL);
        });
        m.lit([middle - 0.6, 45.0, -6.6, 1.2, 1.2, 1.2], 0xff_5a4a);
    }

    fn floor(&self, m: &mut Mason, x: f32, z: f32, wide: f32) {
        m.b([x, 0.0, z, wide, 0.12, 62.0], 0x4a_525b);
        for i in steps(8) {
            for r in steps(3) {
                let shade = chance(i * 5.1 + r * 2.3 + x + z);
                let plate = [x + i * 22.5, 0.0, z + r * 20.67, 22.1, 0.3, 20.3];
                m.b(plate, mix(0xc5_ccd3, 0xb4_bcc4, shade));
            }
        }
        m.lit([x + 2.0, 0.31, z + 60.4, wide - 4.0, 0.1, 0.8], CYAN);
    }

    fn corridor(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, 62.0, wide, 0.3, 24.0], 0x3a_424b);
        let mut x = 4.0;
        while x + 12.0 <= wide {
            m.lit([x, 0.31, 63.4, 12.0, 0.1, 1.0], CYAN);
            m.lit([x, 0.31, 83.6, 12.0, 0.1, 1.0], CYAN);
            x += 26.0;
        }
    }

    /// A little robot that serves the drinks.
    fn cart(&self, m: &mut Mason, x: f32) {
        m.b([x + 4.0, 2.0, 73.0, 16.0, 12.0, 8.0], HULL);
        m.lit([x + 7.0, 6.0, 81.0, 10.0, 5.0, 0.2], 0x10_202b);
        for i in steps(3) {
            let light = pick([CYAN, ORANGE, 0x7f_e89a], i);
            m.lit([x + 8.0 + i * 3.0, 7.6, 81.2, 1.6, 1.6, 0.1], light);
        }
        m.tp([x + 6.0, 14.0, 74.0, 12.0, 5.0, 6.0], PANEL, [0.7, 0.7]);
        m.lit([x + 9.0, 15.4, 78.9, 6.0, 1.6, 0.3], CYAN);
        m.b([x + 11.6, 19.0, 76.6, 0.6, 5.0, 0.6], STEEL);
        m.lit([x + 11.2, 24.0, 76.2, 1.4, 1.4, 1.4], 0xff_5a4a);
        m.b([x + 5.0, 0.0, 74.0, 3.0, 2.0, 6.0], DARK);
        m.b([x + 16.0, 0.0, 74.0, 3.0, 2.0, 6.0], DARK);
        m.b([x, 2.0, 74.0, 4.0, 9.0, 6.0], ORANGE);
        m.b([x + 20.0, 9.0, 74.5, 4.0, 0.6, 5.0], STEEL);
        m.b([x + 20.6, 9.6, 75.0, 2.6, 2.6, 2.6], HULL);
    }

    fn cushion(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 13.0, 0.3, z - 8.0, 26.0, 1.0, 15.0], DARK);
        m.lit([x - 13.0, 1.3, z - 8.0, 26.0, 0.2, 0.8], CYAN);
        m.lit([x - 13.0, 1.3, z + 6.2, 26.0, 0.2, 0.8], CYAN);
        m.lit([x - 13.0, 1.3, z - 8.0, 0.8, 0.2, 15.0], CYAN);
        m.lit([x + 12.2, 1.3, z - 8.0, 0.8, 0.2, 15.0], CYAN);
        m.b([x - 10.0, 1.3, z - 6.0, 20.0, 1.4, 11.0], ORANGE);
    }

    fn back(&self, m: &mut Mason, wall: &Wall) {
        let x = wall.x;
        let (wx, wide) = (x + 64.0, 54.0);
        let all = [x - 2.0, 0.0, -3.0, ROOM, 40.0, 3.0];
        m.holed(all, WALL, [wx, 13.0, wide, 22.0]);
        for i in steps(7) {
            let px = x - 2.0 + i * 30.07;
            if px < wx - 2.0 || px > wx + wide {
                m.b([px, 0.0, -0.1, 1.6, 40.0, 1.2], RIB);
            } else {
                m.b([px, 0.0, -0.1, 1.6, 12.0, 1.2], RIB);
                m.b([px, 36.0, -0.1, 1.6, 4.0, 1.2], RIB);
            }
        }
        m.b([x - 2.0, 36.6, -0.1, ROOM, 1.6, 0.5], wall.room);
        m.b([x - 2.0, 0.0, -0.1, ROOM, 4.0, 0.9], STEEL);
        m.lit([x - 2.0, 39.2, -0.1, ROOM, 0.6, 0.5], 0xdf_f3ff);
        m.b([x - 2.0, 40.0, -3.4, ROOM, 1.4, 4.0], RIB);
        viewport(m, wx, wall);
    }

    /// A screen with a chart.
    fn art(&self, m: &mut Mason, x: f32) {
        m.b([x - 0.5, 16.5, -0.1, 13.0, 11.0, 0.7], DARK);
        m.lit([x + 0.3, 17.3, 0.6, 11.4, 9.4, 0.2], 0x0e_2030);
        for i in steps(5) {
            let bar = if i == 3.0 { ORANGE } else { CYAN };
            let high = 1.5 + chance(i * 3.0 + x) * 6.0;
            m.lit([x + 1.4 + i * 2.1, 18.4, 0.8, 1.3, high, 0.1], bar);
        }
        m.lit([x + 1.2, 25.6, 0.8, 6.0, 0.4, 0.1], 0xdf_e8ff);
    }

    fn low(&self, m: &mut Mason, from: f32, long: f32) {
        m.b([from, 0.0, 60.2, long, 1.2, 1.6], STEEL);
        m.clear([from, 1.2, 60.7, long, 6.0, 0.5], 0x9f_dcf0, 0.18);
        m.lit([from, 7.2, 60.5, long, 0.6, 1.0], CYAN);
        m.b([from, 1.2, 60.2, 1.2, 6.6, 1.6], HULL);
        m.b([from + long - 1.2, 1.2, 60.2, 1.2, 6.6, 1.6], HULL);
    }

    fn glass_wall(&self, m: &mut Mason, wall: &Wall) {
        let (x, z) = (wall.x, wall.z);
        for (from, wide) in [(x - 2.0, 80.0), (x + 102.0, 76.0)] {
            m.b([from, 0.0, z - 2.0, wide, 5.0, 2.0], WALL);
            m.b([from, 3.0, z - 2.2, wide, 1.0, 2.4], wall.room);
            m.b([from, 37.0, z - 2.0, wide, 1.6, 2.0], RIB);
            for p in steps(3) {
                let post = from + p * (wide - 2.0) / 2.0;
                m.b([post, 5.0, z - 2.0, 2.0, 32.0, 2.0], HULL);
            }
            m.clear([from, 5.0, z - 1.3, wide, 32.0, 0.6], 0x9f_dcf0, 0.1);
            m.lit([from, 36.4, z - 1.2, wide, 0.5, 0.5], CYAN);
        }
    }

    fn divider(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 3.0, 0.0, z, 2.0, 6.0, 62.0], WALL);
        m.b([x - 3.3, 6.0, z, 2.6, 0.9, 62.0], ORANGE);
    }

    fn curb(&self, m: &mut Mason, wide: f32) {
        m.b([0.0, 0.0, DEPTH - 1.0, wide, 2.0, 2.0], STEEL);
        let mut x = 8.0;
        while x + 14.0 <= wide {
            m.lit([x, 2.0, DEPTH - 0.6, 14.0, 0.3, 1.0], CYAN);
            x += 30.0;
        }
    }

    fn rug(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        let tint = mix(rug, MAT, 0.25);
        m.all(&[
            ([x - 22.0, 0.3, z + 16.0, 44.0, 0.3, 40.0], MAT),
            ([x - 28.0, 0.3, z + 22.0, 56.0, 0.3, 28.0], MAT),
            ([x - 20.0, 0.5, z + 18.0, 40.0, 0.2, 36.0], tint),
            ([x - 26.0, 0.5, z + 24.0, 52.0, 0.2, 24.0], tint),
            ([x - 17.0, 0.62, z + 21.0, 34.0, 0.15, 30.0], MAT),
            ([x - 23.0, 0.62, z + 27.0, 46.0, 0.15, 18.0], MAT),
        ]);
        for (px, pz) in [(-17.0, 21.0), (15.6, 21.0), (-17.0, 49.6), (15.6, 49.6)] {
            m.lit([x + px, 0.78, z + pz, 1.4, 0.1, 1.4], CYAN);
        }
    }

    fn shelf(&self, m: &mut Mason, x: f32, z: f32, upper: bool, _rug: u32) {
        m.b([x - 18.0, 28.0, z + 1.0, 36.0, 1.2, 6.0], HULL);
        m.lit([x - 18.0, 27.6, z + 6.5, 36.0, 0.4, 0.5], CYAN);
        if upper {
            m.b([x - 13.0, 23.0, z + 0.2, 2.0, 5.0, 2.4], RIB);
            m.b([x + 11.0, 23.0, z + 0.2, 2.0, 5.0, 2.4], RIB);
        } else {
            m.b([x - 17.6, 0.0, z + 1.4, 1.2, 28.0, 1.2], RIB);
            m.b([x + 16.4, 0.0, z + 1.4, 1.2, 28.0, 1.2], RIB);
        }
    }

    fn desk(&self, m: &mut Mason, x: f32, z: f32, rug: u32) {
        m.b([x - 22.0, 9.0, z + 10.0, 44.0, 1.4, 12.0], HULL);
        m.lit([x - 22.0, 9.3, z + 21.9, 44.0, 0.5, 0.3], CYAN);
        m.b([x - 12.0, 0.0, z + 12.0, 24.0, 1.2, 8.0], STEEL);
        m.at([x, 9.0, z + 16.0], [0.0, 0.0, std::f32::consts::PI], |m| {
            m.tp([-19.0, 0.0, -4.5, 38.0, 7.8, 9.0], PANEL, [0.6, 0.75]);
        });
        m.b([x - 20.0, 10.4, z + 13.0, 6.0, 0.4, 7.0], 0x10_202b);
        for i in steps(3) {
            let line = [x - 19.2, 10.81, z + 14.0 + i * 1.8, 4.4 - i, 0.05, 0.6];
            m.lit(line, CYAN);
        }
        m.b([x - 4.0, 0.0, z + 1.5, 8.0, 1.0, 8.0], STEEL);
        m.b([x - 1.0, 1.0, z + 4.5, 2.0, 6.0, 2.0], STEEL);
        m.b([x - 6.0, 7.0, z + 1.0, 12.0, 1.6, 8.6], HULL);
        m.b([x - 5.4, 8.4, z + 1.4, 10.8, 1.0, 7.8], rug);
    }

    fn chair(&self, m: &mut Mason, x: f32, z: f32, cloth: u32) {
        m.b([x - 6.0, 9.4, z + 0.2, 12.0, 11.0, 1.6], HULL);
        m.b([x - 5.0, 10.4, z + 1.7, 10.0, 8.6, 0.5], cloth);
        m.b([x - 7.2, 9.4, z + 0.2, 1.4, 7.0, 5.0], HULL);
        m.b([x + 5.8, 9.4, z + 0.2, 1.4, 7.0, 5.0], HULL);
        m.tp([x - 4.4, 20.4, z + 0.2, 8.8, 2.4, 1.6], HULL, [0.7, 1.0]);
    }

    fn things(&self, m: &mut Mason, x: f32, z: f32, _aisle: bool) {
        m.b([x - 12.4, 10.4, z + 12.4, 2.4, 2.8, 2.4], ORANGE);
        m.b([x + 8.6, 10.4, z + 13.0, 1.7, 0.7, 2.4], HULL);
        m.b([x + 10.6, 10.4, z + 12.0, 3.6, 0.6, 3.6], DARK);
        m.lit_tp([x + 11.0, 11.0, z + 12.4, 2.8, 3.0, 2.8], CYAN, [0.0, 0.0]);
        m.b([x - 13.4, 10.4, z + 17.4, 3.0, 0.3, 3.0], 0xff_d966);
    }

    fn lamp_stand(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x + 16.0, 10.4, z + 13.0, 4.0, 0.8, 4.0], STEEL);
        m.b([x + 16.8, 20.2, z + 13.8, 2.4, 0.8, 2.4], STEEL);
    }

    fn lamp_head(&self, out: &mut Blocks, x: f32, z: f32, on: bool) {
        let tube = [x + 17.3, 11.2, z + 14.3, 1.4, 9.0, 1.4];
        if on {
            out.lit(&Place::HERE, tube, 0xe6_f8ff);
        } else {
            out.solid(&Place::HERE, tube, 0x9a_a3ad);
        }
    }

    fn lamp_glow(&self, x: f32, z: f32) -> V3 {
        [x + 18.0, 16.0, z + 16.0]
    }

    /// A plant under glass.
    fn plant(&self, m: &mut Mason, x: f32, z: f32) {
        m.b([x - 4.5, 0.0, z - 4.5, 9.0, 4.0, 9.0], HULL);
        m.lit([x - 4.6, 3.0, z - 4.6, 9.2, 0.6, 9.2], CYAN);
        m.b([x - 0.5, 4.0, z - 0.5, 1.0, 19.0, 1.0], 0x4b_9159);
        for i in steps(5) {
            let along = x - 2.6 + i % 2.0 * 2.4;
            let back = z - 2.4 + (i + 1.0) % 2.0 * 2.0;
            let leaf = pick([0x62_ad62, 0x4b_9159], i);
            m.b([along, 7.0 + i * 3.4, back, 3.0, 1.2, 3.0], leaf);
        }
        m.clear([x - 3.5, 4.0, z - 3.5, 7.0, 22.0, 7.0], 0xbf_efff, 0.16);
        m.b([x - 4.0, 26.0, z - 4.0, 8.0, 1.6, 8.0], HULL);
    }

    /// A rack of machines with their little lights.
    fn books(&self, m: &mut Mason, x: f32, z: f32, seed: f32) {
        m.b([x + 2.0, 0.0, z + 1.0, 17.0, 29.0, 8.0], DARK);
        for s in steps(7) {
            m.b([x + 3.0, 1.4 + s * 3.9, z + 8.9, 15.0, 3.0, 0.4], MAT);
            for k in steps(5) {
                let green = chance(k * 3.1 + s * 7.7 + seed) > 0.45;
                let light = if green { 0x7f_e89a } else { ORANGE };
                let at = [x + 4.0 + k * 2.4, 2.5 + s * 3.9, z + 9.3, 1.1, 0.7, 0.15];
                m.lit(at, light);
            }
        }
        m.b([x + 2.0, 29.0, z + 1.0, 17.0, 0.8, 8.0], STEEL);
        m.b([x + 19.0, 2.0, z + 3.0, 1.0, 25.0, 1.0], ORANGE);
    }

    fn lounge(&self, m: &mut Mason, x: f32, z: f32) {
        m.at([x + 76.0, 0.0, z + 20.0], [0.0; 3], |m| seat(m, 30.0));
        m.at([x + 76.0, 0.0, z + 20.0], [0.38, 0.0, 0.0], |m| {
            m.at([-17.0, 0.0, 0.0], [0.0; 3], |m| seat(m, 17.0));
        });
        m.at([x + 106.0, 0.0, z + 20.0], [-0.38, 0.0, 0.0], |m| {
            seat(m, 17.0)
        });
        m.tp(
            [x + 84.0, 0.0, z + 43.0, 14.0, 6.0, 10.0],
            STEEL,
            [0.7, 0.7],
        );
        m.b([x + 82.0, 6.0, z + 42.0, 18.0, 1.0, 12.0], HULL);
        m.lit([x + 89.0, 10.0, z + 46.0, 4.0, 4.0, 4.0], CYAN);
        m.lit([x + 85.4, 11.7, z + 47.6, 11.2, 0.4, 0.8], 0xdf_f3ff);
    }

    fn lounge_rug(&self) -> u32 {
        0x5a_a0a8
    }

    fn outer(&self, m: &mut Mason, x: f32, (upper, lower): (u32, u32), side: f32) {
        let inner = if side < 0.0 { x + 3.0 } else { x - 0.4 };
        m.b([x, 0.0, -3.0, 3.0, 40.0, 65.0], WALL);
        m.b([x, 0.0, LOWER, 3.0, 40.0, 63.0], WALL);
        m.b([x - 0.2, 40.0, -3.4, 3.4, 1.4, 65.4], RIB);
        m.b([x - 0.2, 40.0, LOWER - 0.4, 3.4, 1.4, 63.4], RIB);
        m.b([inner, 36.6, -3.0, 0.4, 1.6, 65.0], upper);
        m.b([inner, 36.6, LOWER, 0.4, 1.6, 63.0], lower);
        for i in steps(3) {
            m.b([inner - 0.3, 0.0, -1.0 + i * 30.0, 1.0, 40.0, 1.6], RIB);
            m.b(
                [inner - 0.3, 0.0, LOWER + 1.0 + i * 29.0, 1.0, 40.0, 1.6],
                RIB,
            );
        }
    }

    fn roof(&self, m: &mut Mason, wide: f32, _day: bool, open: bool) {
        let across = wide + 6.0;
        for (z, deep) in [(-3.0, 65.0), (LOWER, DEPTH + 3.0 - LOWER)] {
            m.ceil([-3.0, 41.4, z, across, 1.0, deep], 0xe9_edf1);
        }
        let light = [-3.0, 42.0, 62.0, across, 0.4, 24.0];
        if open {
            m.clear(light, 0xbf_e6ff, 0.06);
        } else {
            m.lit(light, 0x07_0a16);
        }
        for z in [60.6, LOWER - 1.0] {
            m.ceil([-3.0, 39.4, z, across, 2.6, 2.4], RIB);
        }
        let mut x = -1.2;
        while x <= (wide / 30.333).round() * 30.333 {
            m.ceil([x, 39.6, -3.0, 2.4, 1.8, DEPTH + 6.0], PANEL);
            x += 30.333;
        }
        let mut x = 91.0;
        while x < wide {
            for z in [38.0, 122.0] {
                m.lit([x - 10.0, 40.9, z - 4.0, 20.0, 0.5, 8.0], 0xea_f6ff);
            }
            x += ROOM;
        }
        let mut x = 30.0;
        while x < wide {
            m.lit([x - 6.0, 39.2, 60.4, 12.0, 0.3, 1.0], CYAN);
            x += 61.0;
        }
    }

    fn bench(&self, out: &mut Blocks, at: &Place) {
        super::today::bench(out, at, WALL, ORANGE);
    }

    fn in_the_way(&self, spot: &Spot, solid: &mut Vec<[f32; 4]>) {
        if spot.room.is_none() {
            let (x, z) = (spot.x, spot.z);
            solid.push([x + 60.0, z + 20.0, x + 122.0, z + 39.0]);
            solid.push([x + 82.0, z + 42.0, x + 100.0, z + 54.0]);
        }
    }
}
