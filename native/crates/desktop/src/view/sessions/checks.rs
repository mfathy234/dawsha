//! The Side panel's Checks tab: how the checks went after the session's last reply.

use crate::app::turns::TurnMsg;
use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::turns_state::{CardKey, Checks};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, Column, Row};
use iced::Element;

fn latest(app: &App, session: SessionId) -> Option<(&CardKey, &Checks)> {
    let key = app.turns.latest_checks.get(&session)?;
    let checks = app.turns.cards.get(key)?.checks.as_ref()?;
    (!checks.results.is_empty()).then_some((key, checks))
}

pub(super) fn running(app: &App, session: SessionId) -> bool {
    latest(app, session).is_some_and(|(_, checks)| !crate::app::turns::finished(checks))
}

pub(super) fn checks<'a>(app: &'a App, pane: &Pane, look: &Look) -> Element<'a, Msg> {
    let session = pane.snapshot.session;
    let again = crate::app::turns::rerun_key(app, session).map(|key| {
        ui::btn(look, Kind::Default, "Run again")
            .size(ui::Size::Sm)
            .on_press(Msg::Turn(TurnMsg::ChecksAgain(key)))
    });
    let mut actions = Row::new().spacing(ui::tokens::SP_H);
    if let Some(again) = again {
        actions = actions.push(again);
    }
    let Some((key, checks)) = latest(app, session) else {
        return column![
            ui::empty_line(look, "No checks ran after the last reply."),
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "Pick the checks to run in the settings for this project."
            ),
            actions,
        ]
        .spacing(ui::tokens::SP1)
        .into();
    };
    let mut body = Column::with_children(
        checks
            .results
            .iter()
            .map(|result| crate::view::chat_turns::check_row(look, result)),
    )
    .spacing(ui::tokens::SP2);
    let has_output = checks
        .results
        .iter()
        .any(|result| !result.output.is_empty());
    if has_output && crate::app::turns::finished(checks) {
        actions = actions.push(
            ui::btn(look, Kind::Default, "Show full output")
                .size(ui::Size::Sm)
                .on_press(Msg::Turn(TurnMsg::ShowOutput(Some(key.clone())))),
        );
    }
    body = body.push(actions);
    body.into()
}
