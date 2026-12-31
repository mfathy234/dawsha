//! A pull request link a session printed or the Pull request tab found. Only a link into the
//! session folder's own GitHub repository is watched, by its number; any other is shown as a link and
//! nothing asks its host about it.

use super::pr_watch::{folder_of, watched_panes};
use super::{App, Msg};
use crate::pr_watch_ui::{PrLink, PrWatchMsg};
use dawsha_devops::remote::{parse_remote, DevopsRemote, GithubRemote};
use dawsha_devops::watch::WatchState;
use dawsha_devops::watch_text::find_pr_url;
use iced::Task;

/// How many of a terminal's last rows are searched.
const TAIL_ROWS: usize = 60;

/// Looks for a new link in every watched session's terminal.
pub(super) fn scan(app: &mut App) -> Task<Msg> {
    let found: Vec<(String, u64, String)> = watched_panes(app)
        .filter_map(|(pane, _)| {
            let tail = crate::chat_compose::screen_tail(pane.live_lines(), TAIL_ROWS);
            let (number, url) = find_pr_url(&tail)?;
            Some((pane.snapshot.session.0.to_string(), number, url))
        })
        .collect();
    Task::batch(
        found
            .into_iter()
            .map(|(key, number, url)| note(app, key, number, url))
            .collect::<Vec<_>>(),
    )
}

/// The Pull request tab found or opened a pull request for `folder`: its sessions take the link.
pub(super) fn link_folder(app: &mut App, folder: &str, url: &str) -> Task<Msg> {
    let Some((number, url)) = find_pr_url(url) else {
        return Task::none();
    };
    let keys: Vec<String> = watched_panes(app)
        .filter(|(_, cwd)| crate::recent::same(cwd, folder))
        .map(|(pane, _)| pane.snapshot.session.0.to_string())
        .collect();
    Task::batch(
        keys.into_iter()
            .map(|key| note(app, key, number, url.clone()))
            .collect::<Vec<_>>(),
    )
}

/// A session's log says it opened this pull request, whether or not its terminal shows the link.
pub(super) fn link_session(app: &mut App, key: String, url: &str) -> Task<Msg> {
    match find_pr_url(url) {
        Some((number, url)) => note(app, key, number, url),
        None => Task::none(),
    }
}

/// Keeps a new link and reads the folder's own repository to see whether it is watched.
fn note(app: &mut App, key: String, number: u64, url: String) -> Task<Msg> {
    if !app.settings.watch_pull_requests {
        return Task::none();
    }
    let shown = app.pr_watch.states.get(&key).map(|state| &state.url);
    let kept = app.pr_watch.links.get(&key).map(|link| &link.url);
    if shown == Some(&url) || kept == Some(&url) {
        return Task::none();
    }
    let Some(folder) = folder_of(app, &key) else {
        return Task::none();
    };
    let link = PrLink {
        number,
        url: url.clone(),
        watched: None,
    };
    app.pr_watch.links.insert(key.clone(), link);
    crate::work::perform(
        async move { super::git_inventory::origin_url(&folder) },
        move |origin| {
            Msg::PrWatch(PrWatchMsg::Linked {
                key: key.clone(),
                url: url.clone(),
                origin,
            })
        },
    )
}

/// The folder's repository is known: the link is watched, or shown only.
pub(super) fn answered(app: &mut App, key: &str, url: &str, origin: Option<&str>) {
    let Some(link) = app.pr_watch.links.get_mut(key).filter(|l| l.url == url) else {
        return;
    };
    link.watched = Some(watchable(origin, &link.url, link.number));
    app.pr_watch.states.remove(key);
    show_link_only(app);
}

/// Puts the link-only state back where the watcher's answer would otherwise stand.
pub(super) fn show_link_only(app: &mut App) {
    for (key, link) in &app.pr_watch.links {
        if link.watched != Some(false) {
            continue;
        }
        if app.pr_watch.states.get(key).map(|state| &state.url) != Some(&link.url) {
            app.pr_watch
                .states
                .insert(key.clone(), link_state(link.number, &link.url));
        }
    }
}

fn link_state(number: u64, url: &str) -> WatchState {
    WatchState {
        provider: None,
        pipeline: None,
        number,
        title: String::new(),
        url: url.to_string(),
        closed_at: None,
        state: "OPEN".into(),
        is_draft: false,
        head_sha: String::new(),
        head_ref: String::new(),
        base_ref: String::new(),
        merge_state: String::new(),
        review_decision: String::new(),
        phase: "link".into(),
        failed: Vec::new(),
        failed_count: 0,
        pending: 0,
        passed: 0,
    }
}

/// Whether `url` is pull request `number` of the GitHub repository `origin` names.
fn watchable(origin: Option<&str>, url: &str, number: u64) -> bool {
    let remote = origin.and_then(|origin| parse_remote(origin.trim(), &[]));
    let Some(DevopsRemote::Github(found)) = remote else {
        return false;
    };
    let GithubRemote { host, owner, repo } = found;
    url.eq_ignore_ascii_case(&format!("https://{host}/{owner}/{repo}/pull/{number}"))
}

#[cfg(test)]
mod tests {
    use super::watchable;

    #[test]
    fn only_a_link_into_the_folders_own_repository_is_watched() {
        let origin = Some("git@github.com:acme/app.git");
        assert!(watchable(origin, "https://github.com/Acme/app/pull/4", 4));
        assert!(!watchable(origin, "https://github.com/other/app/pull/4", 4));
        assert!(!watchable(origin, "https://evil.test/acme/app/pull/4", 4));
        assert!(!watchable(None, "https://github.com/acme/app/pull/4", 4));
    }
}
