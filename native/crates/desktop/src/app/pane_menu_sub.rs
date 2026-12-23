//! The lists that take the pane menu's place: Move pane, Tag and New terminal.

use super::care::CareMsg;
use super::pane_menu::{Item, PaneMenuMsg, Row, Sub};
use super::sidebar::SidebarMsg;
use super::{App, Msg, LAUNCHERS};
use crate::care::Tag;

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
        Sub::Move => app
            .panes
            .iter()
            .enumerate()
            .map(|(at, each)| {
                let here = if at == i { "  (this pane)" } else { "" };
                let label = format!("{} · {}{here}", at + 1, each.name.to_uppercase());
                let press = (at != i).then(|| act(PaneMenuMsg::Move(session, at)));
                plain(label, press, false)
            })
            .collect(),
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
