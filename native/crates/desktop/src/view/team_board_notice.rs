//! What the Board could not read, in one amber box.

use super::team_board::{act, unread};
use crate::app::{App, Msg};
use crate::team_board_text::fold_notices;
use crate::team_board_ui::TeamBoardMsg as Bm;
use crate::ui::{self, Kind, Look};
use iced::widget::row;
use iced::Element;

/// The notice above the lists, or None when everything was read.
pub(super) fn notice(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let state = &app.team_board;
    let mut rest: Vec<String> = state.error.iter().cloned().collect();
    let mut folded = Default::default();
    if let Some(data) = state.data.as_ref() {
        rest.extend(data.error.clone());
        folded = fold_notices(
            data.projects
                .iter()
                .filter(|project| !app.settings.devops_hidden_project_ids.contains(&project.id))
                .filter_map(|project| Some((project.name.as_str(), project.error.as_deref()?))),
        );
        rest.extend(data.note.clone());
    }
    let crate::team_board_text::Folded {
        lead,
        detail,
        others,
    } = folded;
    rest.extend(others);
    if !detail.is_empty() {
        rest.insert(0, detail);
    }
    if lead.is_empty() && rest.is_empty() {
        return None;
    }
    let fix = ui::btn(look, Kind::Ghost, "Fix in Connected accounts")
        .size(ui::Size::Sm)
        .on_press(Msg::OpenConnectedAccounts);
    let mut actions = row![]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    if unread(app) {
        actions = actions.push(
            ui::btn(look, Kind::Ghost, "Try again")
                .size(ui::Size::Sm)
                .on_press_maybe((!state.loading).then(|| act(Bm::Refresh))),
        );
    }
    Some(ui::board_notice(
        look,
        &lead,
        &rest.join(" "),
        actions.push(fix),
    ))
}
