use super::building::{shell, Made, Plan, CORRIDOR, DESK_X};
use super::facts::{Room, ROOMS};
use super::looks::style;
use super::{Choices, Decor, Light, Mode, Scenery};
use crate::settings::{parse, to_json, Settings};

#[test]
fn saved_choices_come_back_and_unknown_ones_fall_back() {
    for decor in Decor::ALL {
        for (scenery, light) in Scenery::ALL.into_iter().zip(Light::ALL.into_iter().cycle()) {
            let workshop = Choices {
                view: Mode::Flat,
                decor,
                scenery,
                light,
            };
            let saved = to_json(&Settings {
                workshop,
                ..Settings::default()
            });
            assert_eq!(parse(&saved).0.workshop, workshop);
        }
    }
    let odd = r#"{"workshopView":"iso","workshopLook":"castle","workshopScenery":7,"workshopLight":"Night"}"#;
    assert_eq!(parse(odd).0.workshop, Choices::default());
    for key in [
        "workshopView",
        "workshopLook",
        "workshopScenery",
        "workshopLight",
    ] {
        assert!(crate::settings_transfer::KEYS.contains(&key));
    }
}

/// Everywhere the person can get to from `from`, in steps of one.
fn reachable(plan: &Plan, from: (i32, i32)) -> std::collections::HashSet<(i32, i32)> {
    let mut seen = std::collections::HashSet::new();
    let mut open = vec![from];
    while let Some((x, z)) = open.pop() {
        if plan.is_free(x as f32, z as f32) && seen.insert((x, z)) {
            open.extend([(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)]);
        }
    }
    seen
}

#[test]
fn every_look_leaves_the_way_to_every_desk_free() {
    for decor in Decor::ALL {
        for count in 0..=ROOMS {
            let plan = Plan::styled(count, style(decor));
            let seen = reachable(&plan, (12, CORRIDOR as i32 - 4));
            assert!(!seen.is_empty(), "{decor:?}: the way in is blocked");
            assert!(seen.contains(&(-100, 64)), "{decor:?}: the bell");
            for at in 0..count {
                let way = plan.way_in(at, 0).expect("a way in");
                let aisle = (way[1].0 as i32, way[1].1 as i32 + 8);
                assert!(seen.contains(&aisle), "{decor:?}: aisle of room {at}");
                for desk in 0..DESK_X.len() {
                    let (x, z) = plan.desk(at, desk).expect("a desk");
                    let near = seen
                        .iter()
                        .any(|(a, b)| (*a as f32 - x).hypot(*b as f32 - z - 5.0) < 40.0);
                    assert!(near, "{decor:?}: desk {desk} of room {at} of {count}");
                }
            }
        }
    }
}

fn rooms(count: usize) -> Vec<Room> {
    let room = |at: usize| Room {
        name: format!("Room {at}"),
        color: 0x3f_6fb5 + at as u32 * 0x1f_0d07,
        sign: Default::default(),
        desks: Vec::new(),
    };
    (0..count).map(room).collect()
}

#[test]
fn every_look_is_built_of_whole_blocks_and_not_too_many() {
    let plain = Plan::new(4);
    let today = shell(&plain, &rooms(4), &Made::today(true));
    let square = [1.0, 1.0, 0.0, 0.0];
    let tops = today.solid.0.chunks(super::blocks::NUMBERS);
    assert!(tops.into_iter().all(|block| block[16..] == square));
    for decor in Decor::ALL {
        for round in [Scenery::None, Scenery::Sea] {
            let made = Made {
                style: style(decor),
                round,
                day: false,
            };
            let plan = Plan::styled(4, made.style);
            let built = shell(&plan, &rooms(4), &made);
            let parts = [
                &built.solid,
                &built.glass,
                &built.roof_glass,
                &built.left,
                &built.right,
                &built.front,
            ];
            let whole = |blocks: &&super::blocks::Blocks| blocks.0.iter().all(|v| v.is_finite());
            assert!(parts.iter().all(whole), "{decor:?} has a broken block");
            let count: usize = parts.iter().map(|blocks| blocks.count()).sum();
            assert!(count < 3000, "{decor:?} takes {count} blocks");
        }
    }
}

#[test]
fn what_stands_round_is_whole_and_nothing_round_leaves_the_building_alone() {
    let plan = Plan::new(4);
    let plain = shell(&plan, &rooms(4), &Made::today(false));
    assert!(plain.sky.is_none() && plain.adrift.count() == 0);
    for round in Scenery::ALL.into_iter().filter(|s| *s != Scenery::None) {
        for day in [true, false] {
            let made = Made {
                round,
                day,
                ..Made::today(day)
            };
            let built = shell(&plan, &rooms(4), &made);
            assert!(built.sky.is_some(), "{round:?} has no sky");
            let land = built.solid.count() - plain.solid.count();
            assert!((1..7000).contains(&land), "{round:?} takes {land} blocks");
            let mut moved = super::blocks::Blocks::default();
            built.adrift.draw(&mut moved, 31.0);
            assert_eq!(moved.count(), built.adrift.count());
            let all = moved.0.iter().chain(&built.solid.0);
            assert!(
                all.into_iter().all(|v| v.is_finite()),
                "{round:?} is broken"
            );
        }
    }
}
