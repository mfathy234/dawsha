use super::building::{Plan, CORRIDOR, DESK_X};
use super::camera::{Camera, Keys};
use super::crew::{Crew, PARTY};
use super::facts::{rooms, summary, Room, Worker, DESKS, ROOMS};
use crate::frame::model::State;
use crate::pane::Kind;

fn worker(id: u64, state: State) -> Worker {
    Worker {
        id,
        name: format!("Session {id}"),
        kind: Kind::Claude,
        state,
        limited: false,
        done: 0,
        total: 3,
        helpers: 0,
    }
}

fn room(name: &str, desks: Vec<Worker>) -> Room {
    Room {
        name: name.into(),
        color: 0x3f_6fb5,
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
    camera.enter();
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
    let plan = Plan::new(1);
    let mut crew = Crew::default();
    let mut rooms = vec![room("Shop", vec![worker(1, State::Idle); 1])];
    crew.follow(&rooms, &plan, false);
    assert!(!crew.men[&1].seated && !crew.moves(), "in place at once");
    rooms[0].desks[0].state = State::Working;
    crew.follow(&rooms, &plan, false);
    assert!(crew.moves());
    for _ in 0..600 {
        crew.step(0.05);
        crew.follow(&rooms, &plan, false);
    }
    let (x, _) = plan.desk(0, 0).expect("a desk");
    assert!(crew.men[&1].seated && (crew.men[&1].x - x).abs() < 0.1);
    rooms[0].desks[0].state = State::Done;
    rooms[0].desks[0].done = 1;
    crew.follow(&rooms, &plan, false);
    assert!(crew.men[&1].party.is_some() && crew.men[&1].flight.is_some());
    crew.step(PARTY + 0.1);
    assert!(!crew.moves(), "still again after the party");
    rooms[0].desks.clear();
    crew.follow(&rooms, &plan, false);
    assert!(crew.men.is_empty() && DESKS == DESK_X.len());
}

#[test]
fn a_blow_lands_once_and_the_worker_comes_round() {
    let mut weapon = super::weapon::Weapon::default();
    weapon.hit();
    let landed = (0..20).filter(|_| weapon.step(0.05)).count();
    assert_eq!((landed, weapon.moves()), (1, false));
    let plan = Plan::new(1);
    let mut crew = Crew::default();
    let rooms = vec![room("Shop", vec![worker(1, State::Working)])];
    crew.follow(&rooms, &plan, false);
    crew.men.get_mut(&1).expect("a worker").take_hit();
    assert!(crew.men[&1].cry().is_some());
    crew.recover(super::crew::DIZZY + 0.1);
    assert!(!crew.dizzy() && crew.men[&1].cry().is_none() && crew.men[&1].seated);
}

#[test]
fn the_shaders_are_sound() {
    // Read by the same library that reads them when the page opens; a mistake there would close the window.
    for source in [include_str!("scene.wgsl"), include_str!("show.wgsl")] {
        let module = iced::wgpu::naga::front::wgsl::parse_str(source);
        let module = module.unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        let mut check = iced::wgpu::naga::valid::Validator::new(
            iced::wgpu::naga::valid::ValidationFlags::all(),
            iced::wgpu::naga::valid::Capabilities::empty(),
        );
        check.validate(&module).expect("a sound shader");
    }
}
