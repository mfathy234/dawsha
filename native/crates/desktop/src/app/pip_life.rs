//! Keeps Pip's walk, note and events in step with the panes, and carries out the buttons on its note.

use super::companion::count;
use super::{update, App, Layout, Msg};
use crate::companion_prefs::minute_of_day;
use crate::home_needs::{quick_replies, QuickReply};
use crate::mini::Pill;
use crate::pane::{status_tail, Kind};
use crate::pip_life::{
    minutes_text, wav, Note, NoteKind, PipAct, PipEvent, Sound, Walk, CHEER_FOR, LONG_RUN,
    LOOK_EVERY, NUDGE_FOR, RECAP_AWAY, RECAP_FOR, TESTS_EVERY,
};
use crate::pip_recap::{Recap, Waiting};
use crate::pip_stats::Stat;
use iced::Task;
use std::time::Instant;

fn quiet(app: &App) -> bool {
    app.settings.pip.quiet_at(minute_of_day())
}

pub(super) fn play(app: &App, sound: Sound) {
    if app.settings.companion && app.settings.pip.sound && !quiet(app) {
        dawsha_winsafe::play_wav(wav(sound));
    }
}

/// Hearts, and confetti with them for a celebration. Nothing flies with reduced motion.
pub(super) fn burst(app: &mut App, hearts: u32, confetti: bool) {
    if app.reduced_motion || !app.settings.companion {
        return;
    }
    let now = Instant::now();
    if confetti {
        app.pip_life.fx.confetti(now);
    }
    app.pip_life.fx.hearts(hearts, now);
}

enum Cheered {
    Big,
    Small,
}

/// Logs what happened and, for a merge, a mission or a handover, cheers it.
pub(super) fn happened(app: &mut App, event: PipEvent) {
    let now = Instant::now();
    if event == PipEvent::TestsPassed {
        let last = app.pip_life.play.tests_cheered;
        if last.is_some_and(|at| now.saturating_duration_since(at) < TESTS_EVERY) {
            return;
        }
        app.pip_life.play.tests_cheered = Some(now);
    }
    let party = !matches!(event, PipEvent::TestsPassed | PipEvent::LongRun { .. });
    let cheer = event.cheer(app.settings.pip.who);
    let event_kind = match event {
        PipEvent::TestsPassed | PipEvent::ListDone { .. } | PipEvent::LongRun { .. } => {
            Cheered::Small
        }
        _ => Cheered::Big,
    };
    // The news tells finishes, so that none is told twice.
    let told_as_news = matches!(
        event,
        PipEvent::LongRun { .. } | PipEvent::Mission { .. } | PipEvent::ListDone { .. }
    );
    app.pip_life.log(now, event);
    let Some(words) = cheer.filter(|_| !told_as_news) else {
        return;
    };
    if !app.settings.companion || !app.settings.pip.celebrates || quiet(app) {
        return;
    }
    // These come often, so they are quieter and are not sessions cheered.
    let small = matches!(event_kind, Cheered::Small);
    burst(app, if small { 3 } else { 4 }, !small);
    if party {
        super::pip_play::start(app, crate::gesture::Gesture::Party);
    } else {
        app.companion.hop();
        super::pip_play::pleased(app);
    }
    app.pip_life.say(Note {
        kind: NoteKind::Cheer,
        title: None,
        sessions: Vec::new(),
        lines: vec![words],
        actions: Vec::new(),
        until: Some(now + CHEER_FOR),
    });
    if !small {
        count(app, Stat::Cheer);
        play(app, Sound::Done);
    }
}

pub(super) fn tick(app: &mut App, pills: &[Pill], now: Instant) {
    app.pip_life.expire(now);
    sessions(app, pills, now);
    away(app, now);
    if !app.settings.companion {
        app.pip_life.note = None;
        app.pip_life.walk = None;
        return;
    }
    make_way(app, now);
    if app
        .pip_life
        .looked
        .is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY)
    {
        return;
    }
    app.pip_life.looked = Some(now);
    ask(app, now);
    nudge(app, now);
}

/// Notes which sessions started to wait, stopped waiting and finished.
fn sessions(app: &mut App, pills: &[Pill], now: Instant) {
    let mut working = std::collections::HashSet::new();
    let mut waiting = std::collections::HashSet::new();
    let mut finished = Vec::new();
    let mut long = Vec::new();
    let mut began = false;
    for (pane, pill) in app.panes.iter().zip(pills) {
        let session = pane.snapshot.session.0;
        match pill {
            Pill::Working => {
                app.pip_life.working_since.entry(session).or_insert(now);
                working.insert(session);
            }
            Pill::NeedsYou => {
                waiting.insert(session);
                app.pip_life.need_since.entry(session).or_insert_with(|| {
                    began = true;
                    (now, pane.name.clone())
                });
            }
            Pill::Idle | Pill::Ended => {
                if app.pip_life.working.contains(&session) {
                    finished.push((session, pane.name.clone()));
                }
                if let Some(since) = app.pip_life.working_since.remove(&session) {
                    if now.saturating_duration_since(since) >= LONG_RUN {
                        long.push(pane.name.clone());
                    }
                }
            }
        }
    }
    let over: Vec<u64> = app
        .pip_life
        .need_since
        .keys()
        .copied()
        .filter(|session| !waiting.contains(session))
        .collect();
    for session in over {
        app.pip_life.need_since.remove(&session);
    }
    let panes = &app.panes;
    app.pip_life
        .working_since
        .retain(|session, _| panes.iter().any(|pane| pane.snapshot.session.0 == *session));
    app.pip_life.working = working;
    let done = !finished.is_empty();
    if began || done {
        app.pip_ui.napping = false;
    }
    for (session, name) in finished {
        happened(app, PipEvent::Finished { session, name });
    }
    for name in long {
        happened(app, PipEvent::LongRun { name });
    }
    if app.settings.pip.reacts {
        if began {
            play(app, Sound::Needs);
        } else if done {
            play(app, Sound::Done);
        }
    }
}

/// The recap when the person comes back after a while.
fn away(app: &mut App, now: Instant) {
    let present = app.window_focused && app.window_visible;
    if !present {
        app.pip_life.away_since.get_or_insert(now);
        return;
    }
    let Some(since) = app.pip_life.away_since.take() else {
        return;
    };
    let gone = now.saturating_duration_since(since);
    if !app.settings.companion || !app.settings.pip.recap || quiet(app) || gone < RECAP_AWAY {
        return;
    }
    let told = recap(app, since, now);
    if told.is_empty() {
        return;
    }
    let title = format!("Welcome back! {} away.", minutes_text(gone));
    if app.pip_life.say(recap_note(title, told, now + RECAP_FOR)) {
        app.companion.hop();
    }
}

/// What happened since `since`, and who waits now.
pub(super) fn recap(app: &App, since: Instant, now: Instant) -> Recap {
    let waiting: Vec<Waiting> = app
        .pip_life
        .need_since
        .iter()
        .map(|(session, (from, name))| {
            (*session, name.clone(), now.saturating_duration_since(*from))
        })
        .collect();
    crate::pip_recap::recap(app.pip_life.events_since(since), &waiting)
}

pub(super) fn recap_note(title: String, told: Recap, until: Instant) -> Note {
    Note {
        kind: NoteKind::Recap,
        title: Some(title),
        sessions: told.sessions,
        lines: told.lines,
        actions: vec![("Dismiss".to_string(), PipAct::Dismiss)],
        until: Some(until),
    }
}

/// The height the page's own button takes in the bottom-right corner.
fn button_room(app: &App) -> f32 {
    match app.layout {
        Layout::Chat => 96.0,
        Layout::Missions if app.missions.wizard.is_some() => 64.0,
        // Above the bottom panel's tab row, whose chevron is at its right end.
        Layout::Files => 52.0,
        // Above the bottom bar with Console, Runner and Shortcuts.
        Layout::Http => 36.0,
        Layout::Inbox => 128.0,
        Layout::Delivery
            if app
                .delivery
                .detail
                .as_ref()
                .is_some_and(|pane| !pane.drafts.is_empty()) =>
        {
            64.0
        }
        // The peek has a chat's message box or a reply row at its foot.
        Layout::Board => match app.peeked().and_then(|i| app.panes.get(i)) {
            Some(pane) if app.chat.shown(pane.snapshot.session) => 96.0,
            Some(_) => super::sessions::PEEK_REPLY,
            None => 0.0,
        },
        // The message box stands above the pane's own rows.
        Layout::Grid | Layout::Focus => match crate::view::chat_under_corner(app) {
            0.0 => 0.0,
            message_box => message_box + crate::view::footer_room(app),
        },
        _ => 0.0,
    }
}

/// The height at the window's foot a corner message leaves free: the page's own buttons stay in reach.
pub(crate) fn foot_room(app: &App) -> f32 {
    if app.show_settings {
        return 0.0;
    }
    crate::view::footer_room(app).max(button_room(app))
}

/// The widest a notice in the corner is, with the space beside it.
const NOTICE_WIDTH: f32 = 396.0;

/// Sends Pip over a notice that came up in the corner, and back down when it is gone.
fn make_way(app: &mut App, now: Instant) {
    let reach = app.notice_reach.get();
    if (reach - app.pip_life.over_notice).abs() < 1.0 {
        return;
    }
    let from = super::pip_ui::place(app, now);
    let away = app.pip_life.walk.is_some_and(|walk| !walk.home);
    app.pip_life.over_notice = reach;
    let to = corner(app);
    if !away && from != to {
        app.pip_life.walk = Some(Walk {
            from,
            to,
            since: now,
            home: true,
        });
    }
}

/// Pip's place: where it was left, or the bottom right corner; never over the page's corner button.
pub(crate) fn corner(app: &App) -> (f32, f32) {
    if let Some(seat) = super::pip_seat::seat(app) {
        let (left, mut top) = seat.at;
        let notice = app.pip_life.over_notice;
        if notice > 0.0 && left + seat.size > app.window.width - app.db_pane_right() - NOTICE_WIDTH
        {
            top = top.min(app.window.height - notice - 8.0 - seat.size);
        }
        return (left, top);
    }
    let size = app.settings.pip.size.pixels();
    let panel = app.drawer_span() + app.db_pane_right();
    let keep = button_room(app);
    let (left, mut top) = match app.settings.pip.spot {
        Some(spot) => super::pip_ui::from_spot(app, spot),
        None => (
            app.window.width - 16.0 - panel - size,
            app.window.height - 16.0 - crate::view::footer_room(app).max(keep) - size,
        ),
    };
    if keep > 0.0 && left + size > app.window.width - panel - 220.0 {
        top = top.min(app.window.height - keep - 8.0 - size);
    }
    // A notice in the corner is never covered, and never covers Pip.
    let notice = app.pip_life.over_notice;
    if notice > 0.0 && left + size > app.window.width - app.db_pane_right() - NOTICE_WIDTH {
        top = top.min(app.window.height - notice - 8.0 - size);
    }
    super::pip_ui::inside(app, (left, top))
}

/// Sends Pip to `to`, or home for None, from wherever it is now.
fn walk_to(app: &mut App, to: Option<(f32, f32)>, now: Instant) {
    let still = app.reduced_motion || !app.window_visible;
    let here = app
        .pip_life
        .walk
        .map_or_else(|| corner(app), |walk| walk.at(now, still));
    let target = to.unwrap_or_else(|| corner(app));
    match app.pip_life.walk {
        None if to.is_none() => {}
        Some(walk) if walk.home && to.is_none() => {
            if !walk.moving(now) || still {
                app.pip_life.walk = None;
            }
        }
        Some(walk) if walk.to == target && walk.home == to.is_none() => {}
        _ => {
            app.pip_life.walk = Some(Walk {
                from: here,
                to: target,
                since: now,
                home: to.is_none(),
            });
        }
    }
}

/// The question of the session that waits longest, with Pip walking to it.
fn ask(app: &mut App, now: Instant) {
    let waiting = app
        .pip_life
        .need_since
        .iter()
        .min_by_key(|(_, (since, _))| *since)
        .map(|(session, (_, name))| (*session, name.clone()));
    if app.pip_life.answered != waiting.as_ref().map(|(session, _)| *session) {
        app.pip_life.answered = None;
    }
    let prefs = &app.settings.pip;
    // The question stays until it is answered, so it shows only where Pip floats and never covers another page.
    // A chat on screen already shows the question with its own buttons.
    let asking = waiting.filter(|(session, _)| {
        !app.chat_on_screen(dawsha_core::ids::SessionId(*session))
            && prefs.walks
            && prefs.reacts
            && crate::view::pip_walks(app.layout)
            && app.pip_life.answered.is_none()
    });
    let Some((session, name)) = asking else {
        ask_of_orchestrator(app);
        walk_to(app, None, now);
        return;
    };
    let Some(pane) = app.panes.iter().find(|p| p.snapshot.session.0 == session) else {
        return;
    };
    let tail = status_tail(&pane.reading_lines());
    let prompt = crate::home_needs::card_ask(&tail);
    let mut actions = Vec::new();
    if quick_replies(&tail).contains(&QuickReply::Allow) {
        let screen = crate::inbox_page::question(&tail).screen;
        actions.push(("Allow".to_string(), PipAct::Allow(session, screen)));
    }
    actions.push(("Open".to_string(), PipAct::Open(session)));
    app.pip_life.say(Note {
        kind: NoteKind::Ask,
        title: Some(format!("{} needs you", crate::ui::joined(&name))),
        sessions: Vec::new(),
        lines: vec![prompt],
        actions,
        until: None,
    });
    walk_to(app, super::pip_room::stand(app, session), now);
}

/// Near Claude's 5-hour limit, in a chat that other agents already share, Pip suggests Codex.
fn nudge(app: &mut App, now: Instant) {
    let prefs = &app.settings.pip;
    if !prefs.nudges || !prefs.reacts || quiet(app) || app.chat.stretches.len() < 2 {
        return;
    }
    let (Some(active), Some(Kind::Claude)) = (app.chat.active_session(), app.chat.active_kind())
    else {
        return;
    };
    let percent = app
        .panel
        .accounts
        .view
        .as_ref()
        .and_then(|view| view.rows.iter().find(|row| row.active))
        .and_then(|row| row.limits.iter().find(|bar| bar.label.contains('5')))
        .map(|bar| bar.percent);
    let other = app
        .panes
        .iter()
        .find(|pane| pane.kind == Kind::Codex && !pane.ended())
        .map(|pane| pane.snapshot.session.0);
    let (Some(percent), Some(other)) = (percent, other) else {
        return;
    };
    if !app.pip_life.nudge_due(active.0, percent) {
        return;
    }
    let shown = app.pip_life.say(Note {
        kind: NoteKind::Nudge,
        title: None,
        sessions: Vec::new(),
        lines: vec![format!(
            "Claude is at {percent:.0}% of its 5-hour limit. Continue this chat with Codex?"
        )],
        actions: vec![
            ("Switch".to_string(), PipAct::Switch(other)),
            ("Not now".to_string(), PipAct::Dismiss),
        ],
        until: Some(now + NUDGE_FOR),
    });
    if shown {
        app.pip_life.nudged.insert(active.0);
    }
}

/// A button on Pip's note was pressed.
pub(super) fn act(app: &mut App, act: PipAct) -> Task<Msg> {
    app.pip_life.note = None;
    match act {
        PipAct::Dismiss => Task::none(),
        PipAct::OpenRun(run, question) => {
            app.pip_life.put_off = Some((run.clone(), question));
            update(app, Msg::OrchUi(crate::orch::OrchUiMsg::Open(run)))
        }
        PipAct::Allow(session, screen) => {
            app.pip_life.answered = Some(session);
            update(
                app,
                Msg::Page(super::pages::PageMsg::Inbox(
                    super::pages::InboxMsg::Answer(session, screen, QuickReply::Allow),
                )),
            )
        }
        PipAct::Open(session) => {
            app.pip_life.answered = Some(session);
            match app
                .panes
                .iter()
                .position(|pane| pane.snapshot.session.0 == session)
            {
                Some(index) => super::home::home_open(app, index),
                None => Task::none(),
            }
        }
        PipAct::Switch(to) => {
            let shown = update(app, Msg::SetLayout(Layout::Chat));
            let local = app
                .panes
                .iter()
                .any(|pane| pane.snapshot.session.0 == to && pane.local);
            let maker = crate::model_list::maker_of(crate::pane::Kind::Codex, local);
            let model = crate::model_list::as_set(maker);
            let pick = Msg::Switch(crate::app::SwitchMsg::Choose(model));
            let switch = update(app, pick);
            Task::batch([shown, switch])
        }
    }
}

/// A new question of an Orchestrator wakes Pip and sounds, as a session's question does.
pub(super) fn called(app: &mut App) {
    app.pip_ui.napping = false;
    if app.settings.companion && app.settings.pip.reacts {
        play(app, Sound::Needs);
    }
}

/// The waiting question of an Orchestrator, while no session asks and its page is not open.
fn orchestrator_asks(app: &App) -> Option<(String, String)> {
    let prefs = &app.settings.pip;
    if !prefs.walks
        || !prefs.reacts
        || !crate::view::pip_walks(app.layout)
        || app.orch.open.is_some()
        || app.orch.morning.is_some()
    {
        return None;
    }
    app.orch_asks()
        .find(|(run, _)| !app.orch_page_on_screen(&run.id))
        .map(|(run, question)| (run.id.clone(), question.to_owned()))
        .filter(|(run, question)| {
            app.pip_life.put_off.as_ref() != Some(&(run.clone(), question.clone()))
        })
}

fn ask_of_orchestrator(app: &mut App) {
    let Some((run, question)) = orchestrator_asks(app) else {
        app.pip_life.hush(NoteKind::Ask);
        return;
    };
    app.pip_life.say(Note {
        kind: NoteKind::Ask,
        title: Some("The Orchestrator needs you".to_owned()),
        sessions: Vec::new(),
        lines: vec![crate::orch::words::cut(&question, 160)],
        actions: vec![("Open".to_string(), PipAct::OpenRun(run, question))],
        until: None,
    });
}
