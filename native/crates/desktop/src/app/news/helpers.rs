//! Reads the helpers of the open agent sessions, with the reader In this chat uses: it keeps how far each log was
//! read, so a session that did not change is only looked at, never read again.

use super::{
    maker_name, maker_of_kind, minutes, refresh, running, tell, Msg, NewsMsg, READ_BUSY, READ_QUIET,
};
use crate::app::chat_reader::ChatReader;
use crate::app::{App, Layout};
use crate::news::{Kind, News, Open, Show};
use dawsha_agents::worker_logs::WorkerState;
use dawsha_agents::workers::AgentKind;
use dawsha_models::Maker;
use dawsha_sessions::SessionHomes;
use iced::Task;
use std::time::Instant;

const SESSIONS_MAX: usize = 16;

/// A helper as its log last showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub(super) id: String,
    pub(super) maker: Maker,
    pub(super) name: String,
    pub(super) model: Option<String>,
    pub(super) state: WorkerState,
    pub(super) started_ms: i64,
    pub(super) ended_ms: i64,
    /// The last things it did, the newest at the end.
    pub(super) recent: Vec<String>,
}

/// One session's helpers; None when they could not be read.
pub type Read = (u64, Option<Vec<Found>>);

/// Reads the helpers of the open agent sessions off the window's thread.
pub(super) fn read(app: &mut App, now: Instant) -> Task<Msg> {
    if app.news.reading {
        return Task::none();
    }
    // The workshop shows the helpers also to who wants no news of them.
    if app.settings.news.show == Show::Off && app.layout != Layout::Workshop {
        app.news.helpers.clear();
        return Task::none();
    }
    let busy = app.news.spans.values().any(|s| s.stopped_ms.is_none()) || running(app) > 0;
    let every = if busy { READ_BUSY } else { READ_QUIET };
    if app
        .news
        .read_at
        .is_some_and(|at| now.saturating_duration_since(at) < every)
    {
        return Task::none();
    }
    app.news.read_at = Some(now);
    let Some(homes) = app.locations.sessions.clone() else {
        return Task::none();
    };
    let sessions: Vec<_> = app
        .panes
        .iter()
        .filter(|pane| !pane.ended())
        .filter_map(|pane| {
            let request = crate::app::session::request_for(pane)?;
            let agent = crate::chat_log::agent_name(request.agent);
            let id = request.session_id?;
            let begun = pane
                .launch
                .as_ref()
                .and_then(|launch| i64::try_from(launch.started_at).ok());
            let folder = request.folder;
            Some((
                pane.snapshot.session.0,
                agent,
                id,
                folder,
                begun.unwrap_or(0),
            ))
        })
        .take(SESSIONS_MAX)
        .collect();
    if sessions.is_empty() {
        return Task::none();
    }
    app.news.reading = true;
    let reader = app.panel.session.reader.clone();
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                sessions
                    .into_iter()
                    .map(|(session, agent, id, folder, begun)| {
                        // Held for one session at a time, so In this chat does not wait for them all.
                        let each = reader
                            .lock()
                            .ok()
                            .and_then(|mut r| found(&mut r, &homes, agent, &id, &folder, begun));
                        (session, each)
                    })
                    .collect()
            })
            .await
            .unwrap_or_default()
        },
        |reads| Msg::News(NewsMsg::Read(reads)),
    )
}

/// The other agent's workers and the session's own sub-agents, each once, as In this chat lists them.
fn found(
    reader: &mut ChatReader,
    homes: &SessionHomes,
    agent: &str,
    id: &str,
    folder: &str,
    begun_ms: i64,
) -> Option<Vec<Found>> {
    let data = dawsha_supervisor::paths::data_dir();
    let now = Instant::now();
    let workers = reader
        .workers(homes, &data, agent, id, folder, now)
        .unwrap_or_default();
    let helpers = reader
        .helpers_of(homes, agent, id, folder, begun_ms, now)
        .ok()?;
    let mut found: Vec<Found> = workers
        .into_iter()
        .map(|worker| Found {
            maker: match worker.agent {
                AgentKind::Claude => Maker::Claude,
                AgentKind::Codex => Maker::Codex,
            },
            id: worker.id,
            name: worker.title,
            model: (!worker.model.is_empty()).then_some(worker.model),
            state: worker.state,
            started_ms: worker.started_at_ms,
            ended_ms: worker.ended_at_ms,
            recent: recent(worker.recent, worker.activity),
        })
        .collect();
    for helper in helpers {
        if found.iter().any(|each| each.id == helper.id) {
            continue;
        }
        let name = if helper.label.is_empty() {
            helper.activity.clone()
        } else {
            helper.label
        };
        found.push(Found {
            maker: maker_of_kind(agent),
            id: helper.id,
            name,
            model: (!helper.model.is_empty()).then_some(helper.model),
            state: match helper.status.as_str() {
                "running" => WorkerState::Running,
                "failed" => WorkerState::Failed,
                "stopped" => WorkerState::Stopped,
                _ => WorkerState::Done,
            },
            started_ms: helper.started_at_ms,
            ended_ms: helper.ended_at_ms,
            recent: recent(helper.recent, helper.activity),
        });
    }
    Some(found)
}

/// The last things a helper did, with the one it is at now where the list has none.
fn recent(list: Vec<String>, now: String) -> Vec<String> {
    if list.is_empty() && !now.is_empty() {
        return vec![now];
    }
    list
}

/// The helpers that ended since the last read of their session. The first read of a session says nothing, and neither
/// does one that ended before `opened_ms`, when the app opened: long logs are read in parts, so the old helpers of a
/// session turn up one after the other.
fn ended<'a>(before: Option<&[Found]>, found: &'a [Found], opened_ms: i64) -> Vec<&'a Found> {
    let Some(before) = before else {
        return Vec::new();
    };
    found
        .iter()
        .filter(|each| each.state != WorkerState::Running)
        .filter(|each| {
            before
                .iter()
                .find(|was| was.id == each.id)
                .map_or(each.ended_ms >= opened_ms, |was| {
                    was.state == WorkerState::Running
                })
        })
        .collect()
}

pub(super) fn loaded(app: &mut App, reads: Vec<Read>) {
    app.news.reading = false;
    let opened = super::opened_ms(app);
    let mut over = Vec::new();
    for (session, found) in reads {
        let Some(found) = found else {
            continue;
        };
        let before = app.news.helpers.get(&session).map(Vec::as_slice);
        over.extend(
            ended(before, &found, opened)
                .into_iter()
                .map(|each| (session, each.clone())),
        );
        app.news.helpers.insert(session, found);
    }
    let panes = &app.panes;
    app.news
        .helpers
        .retain(|session, _| panes.iter().any(|p| p.snapshot.session.0 == *session));
    for (session, each) in over {
        let left = running(app);
        let news = match each.state {
            WorkerState::Done => {
                let mut line = maker_name(each.maker).to_string();
                if each.ended_ms > each.started_ms {
                    line = format!("{line}, {}", minutes(each.started_ms, each.ended_ms));
                }
                if left > 0 {
                    line = format!("{line}. {left} still working");
                }
                News::new(Kind::Done, format!("helper:{}", each.id), &each.name).line(&line)
            }
            WorkerState::Failed => {
                News::new(Kind::Failed, format!("helper:{}", each.id), &each.name)
                    .line("It reported an error")
            }
            WorkerState::Running | WorkerState::Stopped => continue,
        };
        tell(
            app,
            news.by(each.maker).worker().opens(Open::Session(session)),
        );
    }
    refresh(app, Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper(id: &str, state: WorkerState, ended_ms: i64) -> Found {
        Found {
            id: id.to_string(),
            maker: Maker::Claude,
            name: id.to_string(),
            model: None,
            state,
            started_ms: 0,
            ended_ms,
            recent: Vec::new(),
        }
    }

    #[test]
    fn a_helper_is_news_when_it_ends_and_never_for_an_old_end() {
        const OPENED: i64 = 1000;
        let first = [
            helper("a", WorkerState::Running, 0),
            helper("b", WorkerState::Done, 10),
        ];
        assert!(ended(None, &first, OPENED).is_empty());
        let next = [
            helper("a", WorkerState::Done, 2000),
            helper("b", WorkerState::Done, 10),
            helper("quick", WorkerState::Failed, 2000),
            // Its long log was only now read to its end.
            helper("yesterday", WorkerState::Done, 20),
        ];
        let over: Vec<&str> = ended(Some(&first), &next, OPENED)
            .iter()
            .map(|each| each.id.as_str())
            .collect();
        assert_eq!(over, ["a", "quick"]);
    }
}
