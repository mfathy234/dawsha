use super::building::{Plan, CORRIDOR, DESK_X};
use super::camera::{Camera, Keys};
use super::crew::{Crew, PARTY};
use super::facts::{key_of, rooms, summary, Helper, Room, Who, Worker, DESKS, ROOMS};
use super::review::{self, Review};
use crate::frame::model::State;
use crate::pane::Kind;
use std::time::{Duration, Instant};

fn worker(id: u64, state: State) -> Worker {
    Worker {
        id,
        name: format!("Session {id}"),
        model: None,
        kind: Kind::Claude,
        state,
        limited: false,
        done: 0,
        total: 3,
        notes: 0,
        kept: false,
        helpers: Vec::new(),
    }
}

fn helper(key: u64) -> Helper {
    Helper {
        key,
        name: "a".into(),
        model: None,
        kind: Kind::Claude,
        recent: Vec::new(),
    }
}

fn room(name: &str, desks: Vec<Worker>) -> Room {
    Room {
        name: name.into(),
        color: 0x3f_6fb5,
        sign: Default::default(),
        desks,
    }
}

#[test]
fn a_project_gets_as_many_rooms_as_it_needs_and_nobody_is_lost() {
    let shop = room(
        "Shop",
        (0..3).map(|id| worker(id, State::Working)).collect(),
    );
    let many = room("Many", (10..40).map(|id| worker(id, State::Idle)).collect());
    let (built, left) = rooms(vec![shop, many]);
    assert_eq!(built.len(), ROOMS);
    let names: Vec<&str> = built.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names[..3], ["Shop", "Shop", "Many"]);
    let seated: usize = built.iter().map(|r| r.desks.len()).sum();
    assert_eq!(seated + left, 33);
}

#[test]
fn the_line_counts_a_limited_session_once() {
    let mut stopped = worker(3, State::Working);
    stopped.limited = true;
    let shop = room("Shop", vec![worker(1, State::Needs), stopped]);
    let (needs, rest) = summary(&[shop], 0);
    assert_eq!(needs.as_deref(), Some("1 needs you"));
    assert_eq!(rest, "1 at a limit");
}

/// Everywhere the person can get to from the door, in steps of one.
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
fn every_desk_can_be_walked_up_to_whatever_the_building() {
    for count in 0..=ROOMS {
        let plan = Plan::new(count);
        let seen = reachable(&plan, (12, CORRIDOR as i32 - 4));
        assert!(!seen.is_empty(), "the way in is blocked with {count} rooms");
        for at in 0..count {
            for desk in 0..DESK_X.len() {
                let (x, z) = plan.desk(at, desk).expect("a desk");
                let near = seen
                    .iter()
                    .any(|(a, b)| (*a as f32 - x).hypot(*b as f32 - z - 5.0) < 40.0);
                assert!(near, "desk {desk} of room {at} of {count}");
            }
        }
    }
}

#[test]
fn walls_stop_the_walk() {
    let plan = Plan::new(3);
    let mut camera = Camera::new(&plan);
    camera.enter(&plan);
    for turn in 0..4000u16 {
        let keys = Keys {
            ahead: true,
            run: true,
            left: turn % 7 == 0,
            turn_right: turn % 3 == 0,
            ..Keys::default()
        };
        camera.stroll(0.05, keys, &plan);
        assert!(plan.is_free(camera.x, camera.z), "went into a wall");
    }
}

#[test]
fn a_worker_rests_at_the_cart_and_walks_back_to_its_desk() {
    let now = Instant::now();
    let plan = Plan::new(1);
    let mut crew = Crew::default();
    let mut rooms = vec![room("Shop", vec![worker(1, State::Idle); 1])];
    crew.follow(&rooms, &plan, false, now);
    assert!(!crew.men[&1].seated && !crew.moves(), "in place at once");
    rooms[0].desks[0].state = State::Working;
    crew.follow(&rooms, &plan, false, now);
    assert!(crew.moves());
    for _ in 0..600 {
        crew.step(0.05);
        crew.follow(&rooms, &plan, false, now);
    }
    let (x, _) = plan.desk(0, 0).expect("a desk");
    assert!(crew.men[&1].seated && (crew.men[&1].walk.x - x).abs() < 0.1);
    rooms[0].desks[0].state = State::Done;
    rooms[0].desks[0].done = 1;
    crew.follow(&rooms, &plan, false, now);
    assert!(crew.men[&1].party.is_some() && crew.men[&1].flight.is_some());
    crew.step(PARTY + 0.1);
    assert!(!crew.moves(), "still again after the party");
    rooms[0].desks.clear();
    crew.follow(&rooms, &plan, false, now);
    assert!(crew.men.is_empty() && DESKS == DESK_X.len());
}

#[test]
fn a_worker_stays_at_its_desk_until_it_has_long_nothing_to_do() {
    let plan = Plan::new(2);
    let mut crew = Crew::default();
    let mut rooms = vec![room("Shop", vec![worker(1, State::Working)])];
    let start = Instant::now();
    let later = |seconds| start + Duration::from_secs(seconds);
    crew.follow(&rooms, &plan, false, start);
    rooms[0].desks[0].state = State::Idle;
    for seconds in [1, 3] {
        crew.follow(&rooms, &plan, false, later(seconds));
        assert!(crew.men[&1].seated, "it only just finished");
    }
    rooms[0].desks[0].kept = true;
    crew.follow(&rooms, &plan, false, later(900));
    assert!(crew.men[&1].seated, "the person is typing to it");
    rooms[0].desks[0].kept = false;
    crew.follow(&rooms, &plan, false, later(901));
    assert!(crew.men[&1].seated);
    crew.follow(&rooms, &plan, false, later(1200));
    assert!(crew.men[&1].walks());
    // Typed to again, it is back within two seconds, however far the cart is.
    crew.step(3.0);
    rooms[0].desks[0].kept = true;
    crew.follow(&rooms, &plan, false, later(1201));
    for _ in 0..40 {
        crew.step(0.05);
    }
    assert!(crew.men[&1].seated);
}

#[test]
fn a_lead_waits_at_the_table_for_its_next_helper() {
    let plan = Plan::new(1);
    let mut crew = Crew::default();
    let mut rooms = vec![room("Shop", vec![worker(1, State::Working)])];
    rooms[0].desks[0].helpers = vec![helper(7)];
    let start = Instant::now();
    let later = |seconds| start + Duration::from_secs(seconds);
    crew.follow(&rooms, &plan, true, start);
    assert!(crew.men[&1].huddles());
    rooms[0].desks[0].helpers.clear();
    crew.follow(&rooms, &plan, true, later(2));
    assert!(crew.men[&1].huddles());
    crew.follow(&rooms, &plan, true, later(9));
    assert!(crew.men[&1].seated);
}

#[test]
fn there_is_a_way_past_the_cart_wide_enough_to_walk() {
    for count in 1..=ROOMS {
        let plan = Plan::new(count);
        let free = (60..90).filter(|z| plan.is_free(plan.cart + 12.0, *z as f32));
        assert!(free.count() >= 7, "with {count} rooms");
    }
}

#[test]
fn a_walk_never_goes_through_a_desk() {
    let plan = Plan::new(3);
    let mut crew = Crew::default();
    let start = Instant::now();
    let mut rooms = vec![
        room(
            "Shop",
            vec![worker(1, State::Working), worker(2, State::Working)],
        ),
        room(
            "Site",
            vec![worker(3, State::Working), worker(4, State::Working)],
        ),
        room(
            "Till",
            vec![worker(5, State::Working), worker(6, State::Working)],
        ),
    ];
    crew.follow(&rooms, &plan, false, start);
    let desk = |x: f32, z: f32| {
        let mut spots = plan.spots.iter().filter(|spot| spot.room.is_some());
        spots.any(|spot| {
            let deep = z > spot.z + 10.0 && z < spot.z + 20.0;
            deep && DESK_X.iter().any(|d| (x - spot.x - d).abs() < 18.0)
        })
    };
    let helper = helper(1);
    for turn in 1..5u64 {
        for one in rooms.iter_mut().flat_map(|room| &mut room.desks) {
            one.state = if turn % 2 == 0 {
                State::Idle
            } else {
                State::Working
            };
            let helps = turn == 1 || turn == 3;
            one.helpers = helps.then(|| helper.clone()).into_iter().collect();
        }
        for part in [0, 600, 610, 620] {
            let now = start + Duration::from_secs(turn * 2000 + part);
            // The third time all are called into the office, and then sent back.
            crew.review = (part == 610).then(|| Review::call(&rooms)).flatten();
            crew.follow(&rooms, &plan, false, now);
            for _ in 0..100 {
                crew.step(0.05);
                for man in crew.men.values() {
                    assert!(
                        !desk(man.walk.x, man.walk.z),
                        "{} {}",
                        man.walk.x,
                        man.walk.z
                    );
                }
            }
        }
    }
}

#[test]
fn a_blow_lands_once_and_the_worker_comes_round() {
    let now = Instant::now();
    let mut weapon = super::weapon::Weapon::default();
    weapon.hit();
    let landed = (0..20).filter(|_| weapon.step(0.05)).count();
    assert_eq!((landed, weapon.moves()), (1, false));
    weapon.swap();
    weapon.swap();
    weapon.hit();
    assert!(weapon.shoots() && weapon.step(0.01) && !weapon.step(0.5));
    let plan = Plan::new(1);
    let mut crew = Crew::default();
    let rooms = vec![room("Shop", vec![worker(1, State::Working)])];
    crew.follow(&rooms, &plan, false, now);
    crew.take_hit(Who::lead(1));
    assert!(crew.cry(Who::lead(1)).is_some());
    crew.recover(super::crew::DIZZY + 0.1);
    assert!(!crew.dizzy() && crew.cry(Who::lead(1)).is_none() && crew.men[&1].seated);
}

#[test]
fn the_shaders_are_sound() {
    // Read by the same library that reads them when the page opens; a mistake there would close the window.
    for source in [
        include_str!("scene.wgsl"),
        include_str!("show.wgsl"),
        include_str!("corners.wgsl"),
    ] {
        let module = iced::wgpu::naga::front::wgsl::parse_str(source);
        let module = module.unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        let mut check = iced::wgpu::naga::valid::Validator::new(
            iced::wgpu::naga::valid::ValidationFlags::all(),
            iced::wgpu::naga::valid::Capabilities::empty(),
        );
        check.validate(&module).expect("a sound shader");
    }
}

#[test]
fn a_helper_sits_in_the_room_of_its_lead_and_can_be_hit_alone() {
    let now = Instant::now();
    let mut lead = worker(1, State::Working);
    lead.helpers = ["a", "b"]
        .map(|id| Helper {
            key: key_of(id),
            name: id.into(),
            model: None,
            kind: Kind::Codex,
            recent: Vec::new(),
        })
        .to_vec();
    let rooms = [room("Shop", vec![lead])];
    let plan = Plan::new(1);
    let mut crew = Crew::default();
    crew.follow(&rooms, &plan, true, now);
    let all = crew.everybody(&rooms, &plan);
    assert_eq!(all.len(), 3);
    let lead_at = all[0].1;
    for (who, [x, _, z]) in &all[1..] {
        assert_eq!(who.session, 1);
        assert!((x - lead_at[0]).abs() < 30.0 && z - lead_at[2] > 10.0);
    }
    crew.take_hit(all[1].0);
    assert!(crew.cry(all[1].0).is_some());
    assert!(crew.cry(all[0].0).is_none() && crew.cry(all[2].0).is_none());
}

#[test]
fn a_jump_goes_up_and_lands_on_the_floor_again() {
    let plan = Plan::new(1);
    let mut camera = Camera::new(&plan);
    camera.enter(&plan);
    camera.jump();
    let mut time = 0.0;
    while camera.flies() {
        camera.stroll(0.016, Keys::default(), &plan);
        time += 0.016;
        assert!(time < 1.0, "it never lands");
    }
    assert!(time > 0.4);
}

#[test]
fn everybody_called_lines_up_and_goes_home_again() {
    let plan = Plan::new(3);
    let mut busy = worker(1, State::Working);
    busy.helpers = vec![helper(7), helper(8)];
    let rooms = [
        room("Shop", vec![busy, worker(2, State::Idle)]),
        room(
            "Site",
            vec![worker(3, State::Done), worker(4, State::Needs)],
        ),
        room("Till", vec![worker(5, State::Working)]),
    ];
    let now = Instant::now();
    let mut crew = Crew::default();
    crew.follow(&rooms, &plan, false, now);
    let home = |crew: &Crew| -> Vec<(u64, i32, i32)> {
        let mut all: Vec<_> = crew
            .men
            .iter()
            .map(|(id, man)| (*id, man.walk.x.round() as i32, man.walk.z.round() as i32))
            .collect();
        all.sort_unstable();
        all
    };
    let before = home(&crew);
    let go = |crew: &mut Crew, most: f32| {
        let mut time = 0.0;
        while time < most && crew.moves() {
            crew.step(0.02);
            crew.follow(&rooms, &plan, false, now);
            time += 0.02;
        }
        time
    };
    let called = Review::call(&rooms).expect("somebody is in");
    assert_eq!(called.order, [4, 3, 1, 5, 2]);
    crew.review = Some(called.clone());
    crew.follow(&rooms, &plan, false, now);
    assert!(!crew.gathered());
    assert!(go(&mut crew, 9.0) < 6.0, "they take too long");
    assert!(crew.gathered());
    for (at, id) in called.order.iter().enumerate() {
        let place = review::place(at, called.order.len());
        assert_eq!(crew.men[id].walk.place(), place);
    }
    let office = |crew: &Crew| {
        let all = crew.everybody(&rooms, &plan);
        all.iter().filter(|(_, at)| at[0] < 0.0).count()
    };
    assert_eq!(office(&crew), 7, "the helpers come too");

    crew.review.as_mut().expect("called").turn = Some(0);
    crew.follow(&rooms, &plan, false, now);
    go(&mut crew, 4.0);
    assert_eq!(crew.men[&4].walk.place(), review::STEP);
    assert!(crew.men[&4].up() > 4.0, "on the step");

    crew.review = None;
    crew.follow(&rooms, &plan, false, now);
    go(&mut crew, 9.0);
    assert_eq!((home(&crew), office(&crew)), (before.clone(), 0));

    // With less motion everybody is there at once, and back at once.
    crew.review = Some(called.clone());
    crew.follow(&rooms, &plan, true, now);
    assert!(crew.gathered());
    assert_eq!(office(&crew), 7);
    crew.review = None;
    crew.follow(&rooms, &plan, true, now);
    assert_eq!((home(&crew), office(&crew)), (before.clone(), 0));

    // Sent back while they are still on the way.
    crew.review = Some(called);
    crew.follow(&rooms, &plan, false, now);
    go(&mut crew, 1.5);
    crew.review = None;
    crew.follow(&rooms, &plan, false, now);
    go(&mut crew, 9.0);
    assert_eq!((home(&crew), office(&crew)), (before, 0));
}
