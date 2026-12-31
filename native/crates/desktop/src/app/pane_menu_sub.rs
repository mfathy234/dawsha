//! The lists that take the pane menu's place: Move pane, Tag and New terminal.

use super::care::CareMsg;
use super::own_account::{Move, OwnMsg};
use super::pane_menu::{Item, PaneMenuMsg, Row, Sub};
use super::sidebar::SidebarMsg;
use super::{App, Msg, LAUNCHERS};
use crate::care::Tag;

const MOVE_HINT: &str = "Ctrl+Shift+Alt+← → moves the focused pane";

fn act(message: PaneMenuMsg) -> Msg {
    Msg::PaneMenu(message)
}

/// The accounts to choose from: the main one, then each saved one. `on` says whether one is in use and what its press does.
fn account_rows(app: &App, on: impl Fn(Option<String>) -> (bool, Option<Msg>)) -> Vec<Row> {
    let mut rows = vec![Row::Heading("Main account, changes when you switch")];
    for (n, each) in crate::view::own_account::listed(app)
        .into_iter()
        .enumerate()
    {
        if n == 1 {
            rows.push(Row::Heading("Only this session"));
        }
        let (checked, press) = on(each.id);
        rows.push(Row::Item(Box::new(Item {
            label: each.name,
            icon: None,
            hint: each.note,
            press,
            reason: None,
            danger: false,
            checked,
            mark: None,
            face: Some(each.face),
        })));
    }
    rows
}

/// The accounts a new session of `launcher` can start on.
pub fn start_rows(app: &App, launcher: usize) -> Vec<Row> {
    account_rows(app, |to| {
        (false, Some(Msg::Own(OwnMsg::Start(launcher, to))))
    })
}

pub(super) fn rows(app: &App, i: usize, sub: Sub) -> Vec<Row> {
    let pane = &app.panes[i];
    let session = pane.snapshot.session.0;
    let plain = |label: String, press: Option<Msg>, checked| {
        Row::Item(Box::new(Item {
            label,
            icon: None,
            hint: None,
            press,
            reason: None,
            danger: false,
            checked,
            mark: None,
            face: None,
        }))
    };
    match sub {
        Sub::Move => {
            let here = super::tabs::number(app, i);
            let mut rows: Vec<Row> = super::tabs::fronts(app)
                .into_iter()
                .enumerate()
                .map(|(place, at)| {
                    let this = place + 1 == here;
                    let note = if this { "  (this pane)" } else { "" };
                    let name = app.panes[at].name.to_uppercase();
                    let label = format!("{} · {name}{note}", place + 1);
                    let press = (!this).then(|| act(PaneMenuMsg::Move(session, place)));
                    plain(label, press, false)
                })
                .collect();
            rows.push(Row::Heading(MOVE_HINT));
            rows
        }
        Sub::Tag => {
            let set = |tag| Msg::Sidebar(SidebarMsg::Care(CareMsg::Tag(session, tag)));
            let mut rows: Vec<Row> = Tag::ALL
                .into_iter()
                .map(|tag| {
                    let label = format!("Tag as {}", tag.label());
                    plain(label, Some(set(Some(tag))), pane.mine.tag == Some(tag))
                })
                .collect();
            if pane.mine.tag.is_some() {
                rows.push(plain("Remove tag".into(), Some(set(None)), false));
            }
            rows
        }
        Sub::Account => {
            let refused = super::own_account::move_refused(app, pane);
            let mut rows: Vec<Row> = refused.map(Row::Refused).into_iter().collect();
            let session = pane.snapshot.session;
            rows.extend(account_rows(app, |to| {
                let here = pane.account == to;
                let ask = Msg::Own(OwnMsg::Ask(Move { session, to }));
                (here, (!here && refused.is_none()).then_some(ask))
            }));
            rows
        }
        Sub::Terminal => {
            let shells = |shell: bool| {
                LAUNCHERS
                    .iter()
                    .enumerate()
                    .filter(move |(_, (kind, _, _))| kind.agent().is_none() == shell)
            };
            shells(false)
                .chain(shells(true))
                .map(|(at, (kind, _, _))| {
                    let press = app
                        .link
                        .is_some()
                        .then(|| act(PaneMenuMsg::Terminal(session, at)));
                    let mut row = plain(kind.label().to_string(), press, false);
                    if let Row::Item(item) = &mut row {
                        item.mark = Some(*kind);
                    }
                    row
                })
                .collect()
        }
    }
}
