//! Pip's mood and motion: the mood the sessions give, the hop, the frame cap and reduced motion.

use dawsha_desktop::app::{update, App, Msg, PipMsg};
use dawsha_desktop::companion::{Companion, Mood};
use dawsha_desktop::companion_prefs::{Accessory, Coat, PipChange, PipPrefs, Who};
use dawsha_desktop::gesture::{self, pose, Gesture};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::ui::pip::{draw_pip, Pip};
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::renderer::Headless;
use iced::widget::canvas::Frame;
use iced::{Pixels, Size};
use std::time::Instant;

#[test]
fn waiting_sessions_make_pip_wait_and_working_ones_work() {
    let now = Instant::now();
    let mut pip = Companion::new(now);
    pip.observe(1, 2, now);
    assert_eq!(pip.mood(now), Mood::Waiting);
    pip.observe(0, 2, now);
    assert_eq!(pip.mood(now), Mood::Working);
    pip.observe(0, 0, now);
    assert_eq!(pip.mood(now), Mood::Idle);
}

#[test]
fn a_settings_file_of_2_0_0_keeps_its_companion_and_coats() {
    let saved = serde_json::json!({"who": "mishmish", "palette": "sky", "catPalette": "smoke"});
    let prefs = PipPrefs::from_value(&saved);
    assert_eq!(prefs.who, Who::Mishmish);
    assert_eq!(prefs.worn(false), Coat::Smoke);
    assert_eq!(
        prefs.changed(PipChange::Who(Who::Pip)).worn(false),
        Coat::Sky
    );
    let newer = prefs
        .changed(PipChange::Who(Who::Fen))
        .changed(PipChange::Coat(Coat::Coral));
    assert_eq!(PipPrefs::from_value(&newer.to_value()), newer);
    let newest = prefs
        .changed(PipChange::Who(Who::Codex))
        .changed(PipChange::Coat(Coat::Orchid));
    assert_eq!(PipPrefs::from_value(&newest.to_value()), newest);
    let cat = prefs.changed(PipChange::Who(Who::Mar3y));
    assert_eq!(cat.worn(true), Coat::Snow);
    assert_eq!(PipPrefs::from_value(&cat.to_value()), cat);
    let removed = PipPrefs::from_value(&serde_json::json!({"who": "nova"}));
    assert_eq!(removed.who, Who::Pip);
    let unknown = PipPrefs::from_value(&serde_json::json!({"who": "someone", "fenPalette": "sky"}));
    assert_eq!((unknown.who, unknown.worn(false)), (Who::Pip, Coat::Mint));
}

#[test]
fn a_carried_companion_trails_the_hand_and_comes_to_rest() {
    let start = std::time::Instant::now();
    let at = |frame: u64| start + std::time::Duration::from_millis(frame * 16);
    let carried = (0..20).fold(gesture::Swing::default(), |swing, frame| {
        swing.at(Some(frame as f32 * 12.0), at(frame))
    });
    assert!(carried.angle < -0.1, "{carried:?}");
    let let_go = (20..200).fold(carried, |swing, frame| swing.at(None, at(frame)));
    assert!(let_go.rests(), "{let_go:?}");
}

#[test]
fn a_test_run_is_told_from_other_commands() {
    for command in [
        "cargo test -q",
        "cd app && npm run test:unit",
        "python -m pytest",
    ] {
        assert!(gesture::is_test_run(command), "{command}");
    }
    for command in ["npm install jest-dom", "cargo build", "cat test"] {
        assert!(!gesture::is_test_run(command), "{command}");
    }
}

#[test]
fn every_companion_draws_in_every_mood() {
    let moods = [Mood::Idle, Mood::Working, Mood::Waiting, Mood::Sleeping];
    let gestures = [
        Gesture::Wave,
        Gesture::Play,
        Gesture::Yawn,
        Gesture::Stretch,
        Gesture::Land,
        Gesture::Party,
        Gesture::Worry,
        Gesture::Dance,
        Gesture::Belly,
        Gesture::Cup,
        Gesture::Boxed,
        Gesture::Ful,
    ];
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ));
    let mut renderer = renderer.expect("software renderer is available");
    let mut frame = Frame::new(&renderer, Size::new(64.0, 64.0));
    for &who in Who::ALL {
        for mood in moods {
            for gesture in gestures {
                let pip = Pip {
                    who,
                    mood,
                    breath: 0.0,
                    lift: 4.0,
                    coat: Coat::of(who)[0],
                    accessory: Accessory::Flower,
                    look: (0.0, 0.0),
                    pose: pose(gesture, 0.5, who),
                };
                draw_pip(&mut frame, pip, Size::new(64.0, 64.0));
            }
        }
    }
    renderer.draw_geometry(frame.into_geometry());
}

#[test]
fn the_toy_plays_to_its_end_while_the_companion_sleeps() {
    let mut settings = Settings::default();
    // Not from Windows: a PC may have its animations off.
    settings.more.reduce_motion = dawsha_desktop::settings_more::ReduceMotion::Off;
    let mut app = App::new(None, String::new(), settings);
    let _ = update(&mut app, Msg::Pip(PipMsg::Nap));
    let _ = update(&mut app, Msg::Tick);
    let _ = update(&mut app, Msg::Pip(PipMsg::Play));
    app.pip_ui.napping = true;
    let _ = update(&mut app, Msg::Tick);
    let playing = app.pip_life.play.current().map(|(gesture, _)| gesture);
    assert_eq!(playing, Some(Gesture::Play));
}

#[test]
fn the_second_companion_is_never_the_first_one_and_is_saved() {
    use dawsha_desktop::companion_prefs::Bond;
    let two = PipPrefs::default()
        .changed(PipChange::With(Some(Who::Mar3y)))
        .changed(PipChange::Bond(Bond::Fight));
    assert_eq!((two.who, two.with), (Who::Pip, Some(Who::Mar3y)));
    // Picking the one that is there already swaps the two, from either side.
    let swapped = two.changed(PipChange::Who(Who::Mar3y));
    assert_eq!((swapped.who, swapped.with), (Who::Mar3y, Some(Who::Pip)));
    let back = swapped.changed(PipChange::With(Some(Who::Mar3y)));
    assert_eq!((back.who, back.with), (Who::Pip, Some(Who::Mar3y)));
    assert_eq!(PipPrefs::from_value(&two.to_value()), two);
    let twice = serde_json::json!({"who": "dot", "with": "dot"});
    assert_eq!(PipPrefs::from_value(&twice).with, None);
    assert_eq!(two.changed(PipChange::With(None)).with, None);
}
