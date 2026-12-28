//! Settings > Claude Code features.

use super::{toggle, Block};
use crate::agent_settings::FeatureId;
use crate::app::{App, Msg};
use crate::ui::{self, icons, Look, Role};

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let state = &app.agent_settings;
    let items = [FeatureId::TodoTools, FeatureId::Tasks]
        .into_iter()
        .map(|id| {
            let on = state
                .features
                .iter()
                .any(|feature| feature.id == id && feature.on);
            toggle(
                look,
                id.label(),
                Some(id.description().into()),
                on,
                state
                    .busy
                    .is_none()
                    .then_some(Msg::SetAgentFeature(id, !on)),
            )
            .icon(icons::TOOL_TODO)
        })
        .collect();
    let mut blocks = vec![Block::Group(
        "Switches",
        "Changes apply to new Claude sessions, not ones already open.",
        items,
    )];
    if let Some(path) = &state.features_file {
        blocks.push(Block::Free(
            ui::t(look, Role::Caption, path.display().to_string()).into(),
        ));
    }
    if let Some(error) = &state.features_error {
        blocks.push(Block::Free(ui::callout(
            look,
            ui::Severity::Error,
            error.clone(),
            None,
        )));
    }
    blocks
}
