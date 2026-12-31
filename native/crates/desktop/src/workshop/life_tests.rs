use super::building::Plan;
use super::camera::Camera;
use super::crew::{pose, Crew};
use super::facts::{Room, Worker};
use super::leisure::window;
use super::looks::style;
use super::math::project;
use super::people::Doing;
use super::planners::Planners;
use super::planning::{self, Board, Card, Column, SEATS};
use super::Decor;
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
        total: 0,
        notes: 0,
        kept: false,
        helpers: Vec::new(),
    }
}

fn rooms(desks: Vec<Worker>) -> Vec<Room> {
    vec![Room {
        name: "Shop".into(),
        color: 0x3f_6fb5,
        sign: Default::default(),
        desks,
    }]
}

fn card(key: u64, column: Column) -> Card {
    Card {
        key,
        title: format!("Task {key}"),
        note: String::new(),
        column,
        kind: Kind::Codex,
        asks: false,
        held: column == Column::Working,
    }
}

fn board(cards: Vec<Card>) -> Board {
    Board {
        key: 1 << 63,
        run: "run".into(),
        name: "Shop".into(),
        lead: Kind::Claude,
        talks: false,
        cards,
    }
}

/// Lets the room go on until nobody moves; says whether the card was off the board on the way.
fn settle(planners: &mut Planners, board: &Board, plan: &Plan, tall: bool) -> bool {
    let mut off = false;
    for _ in 0..2000 {
        planners.follow(std::slice::from_ref(board), plan, tall, false);
        planners.step(0.05);
        off |= planners.hangs(board, &board.cards[0]).is_none();
        if !planners.moves() {
            break;
        }
    }
    assert!(!planners.moves(), "the room comes to rest");
    off
}

#[test]
fn a_card_moves_only_when_its_task_does_and_somebody_carries_it() {
    for decor in [Decor::Today, Decor::Office] {
        let look = style(decor);
        let plan = Plan::with_boards(1, 1, look);
        let spot = plan.spots.iter().find(|spot| spot.board == Some(0));
        let spot = spot.expect("the run has a room");
        let column = |planners: &Planners, board: &Board| {
            let (at, _) = planners.hangs(board, &board.cards[0]).expect("it hangs");
            Column::ALL
                .into_iter()
                .find(|c| planning::slot(spot.x, spot.z, *c, 0, 1).0[0] == at[0])
        };
        let mut board = board(vec![card(7, Column::Working)]);
        let mut planners = Planners::default();
        assert!(!settle(&mut planners, &board, &plan, look.people()));
        assert_eq!(column(&planners, &board), Some(Column::Working));
        assert_eq!(
            planners.people(&board).len(),
            2,
            "the lead and who has the card"
        );

        // The task is checked now: the card is taken down, carried, and hangs under Checking.
        board.cards[0].column = Column::Checking;
        planners.follow(std::slice::from_ref(&board), &plan, look.people(), false);
        assert_eq!(
            column(&planners, &board),
            Some(Column::Working),
            "not at once"
        );
        assert!(settle(&mut planners, &board, &plan, look.people()));
        assert_eq!(column(&planners, &board), Some(Column::Checking));

        // With less motion it hangs where it belongs at once, and nobody walks.
        board.cards[0].column = Column::Done;
        board.cards[0].held = false;
        planners.follow(std::slice::from_ref(&board), &plan, look.people(), true);
        assert_eq!(column(&planners, &board), Some(Column::Done));
        assert!(!planners.moves() && planners.people(&board).len() == 1);
    }
}

#[test]
fn no_run_means_no_room_and_a_room_leaves_every_place_free_to_stand_on() {
    for decor in Decor::ALL {
        let look = style(decor);
        let none = Plan::with_boards(3, 0, look);
        assert_eq!(none, Plan::styled(3, look));
        assert!(none.spots.iter().all(|spot| spot.board.is_none()));
        for boards in 1..=planning::BOARDS {
            let plan = Plan::with_boards(3, boards, look);
            let rooms = plan.spots.iter().filter(|spot| spot.board.is_some());
            assert_eq!(rooms.clone().count(), boards);
            assert!((0..3).all(|room| plan.way_in(room, 0).is_some()));
            for spot in rooms {
                assert!(spot.upper, "{decor:?}: the board needs the long wall");
                let (x, z) = (spot.x, spot.z);
                let mut places = vec![planning::door(x, z)[1]];
                places.extend([false, true].map(|close| planning::stand(x, z, close).at));
                places.extend(Column::ALL.map(|column| planning::before(x, z, column)));
                let (lx, lz, _) = planning::lead(x, z);
                places.push((lx, lz));
                for seat in 0..SEATS {
                    let (sx, sz, _) = planning::seat(x, z, seat, look.people());
                    places.push((sx, sz));
                }
                for (px, pz) in places {
                    assert!(plan.is_free(px, pz), "{decor:?}: {px} {pz} is not free");
                }
            }
        }
    }
}

#[test]
fn two_who_finished_talk_by_turns_and_one_alone_looks_out_until_there_is_work() {
    let plan = Plan::with_boards(1, 0, style(Decor::Office));
    let start = Instant::now();
    let mut both = rooms(vec![worker(1, State::Done), worker(2, State::Done)]);
    let mut crew = Crew::of(true);
    crew.follow(&both, &plan, false, start);
    let (a, b) = (&crew.men[&1], &crew.men[&2]);
    assert_eq!(
        (a.walk.x - b.walk.x).abs(),
        16.0,
        "side by side at the cart"
    );
    for _ in 0..42 {
        crew.step(0.05);
    }
    let says = |crew: &Crew, rooms: &[Room], at: usize| {
        let worker = &rooms[0].desks[at];
        pose(&crew.men[&worker.id], worker, 0.0).says
    };
    let first = (says(&crew, &both, 0), says(&crew, &both, 1));
    assert!(matches!(first, (Some(one), Some(other)) if (one > 0.5) != (other > 0.5)));
    for _ in 0..84 {
        crew.step(0.05);
    }
    let then = (says(&crew, &both, 0), says(&crew, &both, 1));
    assert!(matches!((first, then), ((Some(a), _), (Some(b), _)) if (a > 0.5) != (b > 0.5)));
    // One of them gets work: it walks back, and the other has nobody to talk to.
    both[0].desks[0].state = State::Working;
    crew.follow(&both, &plan, false, start + Duration::from_secs(5));
    assert!(crew.men[&1].walks() && says(&crew, &both, 1).is_none());

    // Alone, after a long rest, it goes to the window; with work it goes back to its desk.
    let mut one = rooms(vec![worker(3, State::Done)]);
    let mut crew = Crew::of(true);
    crew.follow(&one, &plan, false, start);
    crew.follow(&one, &plan, false, start + Duration::from_secs(41));
    for _ in 0..400 {
        crew.step(0.05);
    }
    assert_eq!(crew.men[&3].walk.place(), window(&plan));
    assert!(pose(&crew.men[&3], &one[0].desks[0], 0.0).cup);
    one[0].desks[0].state = State::Working;
    crew.follow(&one, &plan, false, start + Duration::from_secs(60));
    for _ in 0..400 {
        crew.step(0.05);
    }
    assert!(crew.men[&3].seated);
}

#[test]
fn finished_work_is_a_stretch_for_people_only_and_less_motion_keeps_todays_places() {
    let plan = Plan::with_boards(1, 0, style(Decor::Office));
    let start = Instant::now();
    let stretches = |tall: bool, still: bool| {
        let mut held = rooms(vec![worker(1, State::Working)]);
        let mut crew = Crew::of(tall);
        crew.follow(&held, &plan, still, start);
        held[0].desks[0].state = State::Done;
        crew.follow(&held, &plan, still, start + Duration::from_secs(1));
        let pose = pose(&crew.men[&1], &held[0].desks[0], 0.0);
        (pose.doing == Doing::Stretches, pose.cup, crew.moves())
    };
    assert_eq!(stretches(true, false), (true, false, true));
    assert!(!stretches(false, false).0 && !stretches(true, true).0);
    assert!(!stretches(true, true).2, "less motion: nothing moves");

    let places = |tall: bool| {
        let room = |ids: [u64; 2]| {
            let desks = ids.map(|id| worker(id, State::Idle)).to_vec();
            rooms(desks).into_iter().next().expect("a room")
        };
        let held = [room([1, 2]), room([3, 4])];
        let two = Plan::with_boards(2, 0, style(Decor::Office));
        let mut crew = Crew::of(tall);
        crew.follow(&held, &two, true, start);
        crew.follow(&held, &two, true, start + Duration::from_secs(90));
        let at = |id: u64| crew.men[&id].walk.place();
        [1, 2, 3, 4].map(at)
    };
    assert_eq!(places(true), places(false));
}

#[test]
fn both_standing_places_show_the_board_from_end_to_end_in_a_wide_and_a_narrow_picture() {
    let plan = Plan::with_boards(1, 1, style(Decor::Office));
    let spot = plan.spots.iter().find(|spot| spot.board == Some(0));
    let spot = spot.expect("the run has a room");
    // The picture beside the panel in a window of 1480 by 810 and of 1100 by 600, a very wide one and a narrow one.
    let pictures = [
        (1070.0, 640.0),
        (690.0, 430.0),
        (1480.0, 500.0),
        (600.0, 500.0),
    ];
    for (wide, high) in pictures {
        for close in [false, true] {
            let to = planning::stand(spot.x, spot.z, close);
            let mut camera = Camera::new(&plan);
            camera.inside = 1.0;
            camera.stand(to.at, (to.heading, to.tilt), to.wide);
            let sight = camera.sight(&plan, wide / high, true);
            for corner in planning::corners(spot.x, spot.z) {
                let (x, y) = project(&sight.lens, corner).expect("before the eyes");
                let shown = (0.02..0.98).contains(&x) && (0.02..0.98).contains(&y);
                assert!(shown, "{wide} by {high}, close {close}: {x} {y}");
            }
        }
    }
}

#[test]
fn the_lead_stays_in_view_beside_the_board_and_covers_no_card() {
    let plan = Plan::with_boards(1, 1, style(Decor::Office));
    let spot = plan.spots.iter().find(|spot| spot.board == Some(0));
    let spot = spot.expect("the run has a room");
    let (lead_x, lead_z, _) = planning::lead(spot.x, spot.z);
    let pictures = [(1070.0, 640.0), (690.0, 430.0), (600.0, 500.0)];
    for (wide, high) in pictures {
        for close in [false, true] {
            let place = planning::stand(spot.x, spot.z, close);
            let mut camera = Camera::new(&plan);
            camera.inside = 1.0;
            camera.stand(place.at, (place.heading, place.tilt), place.wide);
            let sight = camera.sight(&plan, wide / high, true);
            let bounds = |points: &[[f32; 3]]| {
                let points: Vec<_> = points
                    .iter()
                    .map(|point| project(&sight.lens, *point).expect("in front of the eyes"))
                    .collect();
                (
                    points
                        .iter()
                        .map(|point| point.0)
                        .fold(f32::INFINITY, f32::min),
                    points
                        .iter()
                        .map(|point| point.0)
                        .fold(f32::NEG_INFINITY, f32::max),
                    points
                        .iter()
                        .map(|point| point.1)
                        .fold(f32::INFINITY, f32::min),
                    points
                        .iter()
                        .map(|point| point.1)
                        .fold(f32::NEG_INFINITY, f32::max),
                )
            };
            let person = [
                [lead_x - 5.5, 0.0, lead_z - 3.0],
                [lead_x - 5.5, 27.0, lead_z - 3.0],
                [lead_x + 5.5, 0.0, lead_z + 3.0],
                [lead_x + 5.5, 27.0, lead_z + 3.0],
            ];
            let (left, right, top, bottom) = bounds(&person);
            assert!(
                (0.02..0.98).contains(&left)
                    && (0.02..0.98).contains(&right)
                    && (0.02..0.98).contains(&top)
                    && (0.02..0.98).contains(&bottom),
                "{wide} by {high}, close {close}: lead {left} {right} {top} {bottom}"
            );
            let card_left = [
                [spot.x + planning::LEFT + 2.0, 8.7, spot.z + planning::FACE],
                [spot.x + planning::LEFT + 2.0, 27.7, spot.z + planning::FACE],
            ];
            let (card_left, _, _, _) = bounds(&card_left);
            assert!(
                right < card_left,
                "{wide} by {high}, close {close}: lead covers a card"
            );
        }
    }
}
