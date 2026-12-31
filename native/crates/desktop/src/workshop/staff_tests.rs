use super::facts::{Room, Worker};
use super::gpu_figures::NUMBERS;
use super::looks::style;
use super::picture::Moment;
use super::stage::View;
use super::world::World;
use super::{Decor, Scenery};
use crate::frame::model::State;
use crate::pane::Kind;
use std::time::Instant;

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

/// One room with somebody at work and somebody with nothing to do.
fn view(decor: Decor) -> View {
    View {
        rooms: vec![Room {
            name: "Shop".into(),
            color: 0x3f_6fb5,
            sign: Default::default(),
            desks: vec![worker(1, State::Working), worker(2, State::Idle)],
        }],
        day: true,
        decor,
        scenery: Scenery::None,
        still: false,
        picked: None,
        walking: false,
        card: 0.0,
        keys: true,
        review: None,
        resets: 0,
        slate: Default::default(),
        plans: Vec::new(),
        stand: None,
    }
}

fn world(view: &View) -> World {
    let mut world = World::new(view);
    world
        .crew
        .follow(&view.rooms, &world.plan, true, Instant::now());
    world.cast(view, 0.0);
    world
}

#[test]
fn people_work_in_the_white_office_only_and_the_other_looks_keep_their_light() {
    let today = style(Decor::Today).daylight();
    for decor in Decor::ALL {
        let look = style(decor);
        assert_eq!(look.people(), decor == Decor::Office, "{decor:?}");
        if decor != Decor::Office {
            assert_eq!(look.daylight(), today, "{decor:?}");
        }
    }
    assert_eq!(Decor::from_id(Some("office")), Decor::Office);
}

#[test]
fn people_are_drawn_whole_and_on_the_floor_and_no_other_look_draws_any() {
    for decor in Decor::ALL {
        let view = view(decor);
        let world = world(&view);
        let sight = world.camera.sight(&world.plan, 1.6, false);
        let moment = Moment {
            rooms: &view.rooms,
            plan: &world.plan,
            shell: &world.shell,
            style: style(decor),
            still: &world.still,
            still_stamp: world.hash,
            crew: &world.crew,
            staff: &world.staff,
            cat: &world.cat,
            camera: &world.camera,
            time: world.time,
            day: true,
            weapon: &world.weapon,
            darts: &world.darts,
            calm: false,
            lively: false,
            plans: &view.plans,
            planners: &world.planners,
            high: 600.0,
            slate: &view.slate,
        };
        let frame = moment.frame(&sight, 1);
        if decor != Decor::Office {
            assert!(frame.people.is_empty(), "{decor:?} has people");
            assert!(frame.people_order.is_empty(), "{decor:?} has people");
            continue;
        }
        let count = frame.people.len() / NUMBERS;
        assert!(count > 4000, "two people are {count} points");
        assert!(frame.people.iter().all(|v| v.is_finite()));
        assert!(frame.people_order.iter().all(|at| (*at as usize) < count));
        let high = frame.people.chunks(NUMBERS).map(|point| point[1]);
        let (lowest, highest) = high.fold((f32::MAX, f32::MIN), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        assert!((-1.3..0.6).contains(&lowest), "feet at {lowest}");
        assert!((20.0..29.0).contains(&highest), "a head at {highest}");
    }
}

#[test]
fn a_change_of_pose_goes_softly_and_then_everything_rests() {
    let mut view = view(Decor::Office);
    let mut world = world(&view);
    assert!(!world.staff.moves(), "nobody moves when the page opens");
    view.rooms[0].desks[0].state = State::Needs;
    world
        .crew
        .follow(&view.rooms, &world.plan, true, Instant::now());
    world.cast(&view, 0.1);
    assert!(world.staff.moves(), "it raises its hand, not at once");
    for _ in 0..6 {
        world.cast(&view, 0.1);
    }
    assert!(!world.staff.moves());
    view.decor = Decor::Today;
    world.rebuild(&view);
    world.cast(&view, 0.1);
    assert!(world.staff.get(super::Who::lead(1)).is_none());
}
