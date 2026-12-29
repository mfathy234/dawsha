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
            crate::view::own_account::choices(app)
                .into_iter()
                .map(|(to, label)| {
                    let here = pane.account == to;
                    let session = pane.snapshot.session;
                    let ask = OwnMsg::Ask(Move { session, to });
                    let press = (!here && refused.is_none()).then_some(Msg::Own(ask));
                    let mut row = plain(label, press, here);
                    if let (Row::Item(item), false) = (&mut row, here) {
                        item.reason = refused;
                    }
                    row
                })
                .collect()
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
