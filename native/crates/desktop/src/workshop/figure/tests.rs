use super::super::math::{unit, V3};
use super::arms::reach;
use super::body::{build, joint, Agent, Body, Hair, Spec, JOINTS};
use super::calc::{add, scale};
use super::cast;
use super::mesh::POINT;
use super::pose::{joints, solve, stance, Act, Around};
use crate::pane::Kind;

const HAIR: [Hair; 7] = [
    Hair::Short,
    Hair::Crop,
    Hair::Part,
    Hair::Balding,
    Hair::Bun,
    Hair::Curly,
    Hair::Bob,
];

fn person() -> Spec {
    Spec {
        height: 1.75,
        build: 1.0,
        shoulders: 1.0,
        hips: 1.0,
        belly: 0.0,
        jaw: 1.0,
        skin: 0xe0_ac86,
        hair: Hair::Part,
        hair_color: 0x3a_2618,
        jacket: Some(0x2b_2e34),
        shirt: 0xee_f1f0,
        trousers: 0x2b_2e34,
        shoes: 0x11_1111,
        tie: true,
        rolled: false,
        agent: Agent::Claude,
    }
}

fn place() -> Around {
    Around {
        desk: 0.73,
        keys: 0.575,
        table: 1.05,
        table_keys: 0.46,
        seated: false,
        phase: 1.2,
        look: Some([1.0, 1.5, 2.0]),
        tuck: 0.07,
        beat: 0.9,
        says: None,
        reach: 1.3,
    }
}

/// Every point of the figure moved by its two joints.
fn skinned(body: &Body, matrices: &[[f32; 12]; JOINTS]) -> Vec<V3> {
    body.mesh
        .points
        .as_chunks::<POINT>()
        .0
        .iter()
        .map(|p| {
            let (a, b) = (matrices[p[9] as usize], matrices[p[10] as usize]);
            let share = p[11];
            [0, 1, 2].map(|row| {
                let by = |m: &[f32; 12]| {
                    m[row * 4] * p[0]
                        + m[row * 4 + 1] * p[1]
                        + m[row * 4 + 2] * p[2]
                        + m[row * 4 + 3]
                };
                by(&a) * share + by(&b) * (1.0 - share)
            })
        })
        .collect()
}

#[test]
fn every_look_makes_a_sound_surface() {
    let agents = [Agent::Claude, Agent::Codex, Agent::Antigravity];
    for (i, hair) in HAIR.into_iter().enumerate() {
        for jacket in [Some(0x25_334c), None] {
            let spec = Spec {
                hair,
                jacket,
                tie: i % 2 == 0,
                rolled: jacket.is_none(),
                belly: 0.03,
                build: 1.18,
                agent: agents[i % 3],
                ..person()
            };
            let mesh = build(&spec).mesh;
            assert!(mesh.points.iter().all(|v| v.is_finite()), "{hair:?}");
            assert!(mesh.order.iter().all(|&at| (at as usize) < mesh.count()));
            for p in mesh.points.as_chunks::<POINT>().0 {
                let long = (p[3] * p[3] + p[4] * p[4] + p[5] * p[5]).sqrt();
                assert!((long - 1.0).abs() < 1e-3, "{hair:?}: normal {long}");
                for carrier in [p[9], p[10]] {
                    assert!(carrier.fract() == 0.0 && (0.0..JOINTS as f32).contains(&carrier));
                }
                assert!((0.0..=1.0).contains(&p[11]));
            }
            let triangles = mesh.order.len() / 3;
            assert!(
                (3_500..=5_150).contains(&triangles),
                "{hair:?}: {triangles}"
            );
        }
    }
}

#[test]
fn every_act_keeps_the_figure_between_floor_and_ceiling() {
    // Each act and whether it is done seated.
    let acts = [
        (Act::Stand, false),
        (Act::Type, true),
        (Act::Bench, false),
        (Act::Cup, false),
        (Act::Cup, true),
        (Act::Talk, false),
        (Act::Point, false),
        (Act::Ask, true),
        (Act::Sleep, true),
        (Act::Walk, false),
        (Act::Rest, true),
        (Act::Stretch, true),
        (Act::Reach, false),
    ];
    for height in [1.60, 1.88] {
        let body = build(&Spec { height, ..person() });
        for (act, seated) in acts {
            let around = Around { seated, ..place() };
            for time in [0.0, 1.3, 5.1, 8.7] {
                let stood = stance(&body, &solve(&body, act, time, &around));
                assert!(stood.at.iter().flatten().all(|v| v.is_finite()), "{act:?}");
                let points = skinned(&body, &joints(&body, &stood));
                let low = points.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
                let high = points.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
                assert!(low > -0.09, "{act:?} at {time}: {low}");
                assert!(high < body.tall + 0.6, "{act:?} at {time}: {high}");
                if act == Act::Cup {
                    // The cup stays by the mouth or lower, seated or not.
                    let [wrist, head] = [joint::R_WRIST, joint::HEAD].map(|j| stood.at[j][1]);
                    assert!(
                        wrist < head,
                        "seated {seated} at {time}: {wrist} over {head}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_wrist_reaches_a_place_within_the_arm() {
    let body = build(&person());
    let mut turns = solve(&body, Act::Stand, 0.0, &place());
    turns.turn = [super::turn::Turn::NONE; JOINTS];
    turns.root = body.rest[joint::PELVIS];
    let way = unit([-0.3, -0.4, 0.8]);
    let target = add(body.rest[joint::R_SHOULDER], scale(way, 0.4));
    reach(&body, &mut turns, -1.0, target, [-0.6, -1.0, -0.4]);
    let wrist = stance(&body, &turns).at[joint::R_WRIST];
    for (got, wanted) in wrist.into_iter().zip(target) {
        assert!((got - wanted).abs() < 0.01, "{wrist:?} for {target:?}");
    }
}

#[test]
fn a_session_keeps_its_person_and_a_helper_has_no_jacket() {
    let mut seen: Vec<Spec> = Vec::new();
    for id in 0..40 {
        let spec = cast::spec(id, Kind::Claude, false);
        assert_eq!(spec, cast::spec(id, Kind::Claude, false));
        if !seen.contains(&spec) {
            seen.push(spec);
        }
        let helper = cast::spec(id, Kind::Codex, true);
        assert!(helper.jacket.is_none() && helper.rolled && !helper.tie);
    }
    assert!(seen.len() >= 10);
}
