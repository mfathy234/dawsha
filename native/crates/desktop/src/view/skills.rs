//! The questions about the Dawsha skill, drawn over the window.

use crate::app::Msg;
use crate::panel::SkillsState;
use crate::skills_view;
use crate::theme::Palette;
use crate::ui::{self, Look};
use iced::Element;

/// The Remove question for the Dawsha skill, drawn over the window while it is open.
pub(super) fn remove_dialog<'a>(state: &SkillsState, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let consequence = format!(
        "will be deleted from {} (skills/dawsha/SKILL.md). Agents stop knowing the dawsha agent commands. Your other skills stay.",
        skills_view::installed_agents(state.status.as_ref())
    );
    ui::dialog_layer(
        &look,
        ui::confirm(
            &look,
            ui::Verb::Remove,
            "skill",
            "dawsha",
            &consequence,
            Msg::ConfirmRemoveSkill,
            Msg::CancelRemoveSkill,
        ),
    )
}

/// The question before files that differ are written over, naming them.
pub(super) fn replace_dialog<'a>(state: &SkillsState, p: Palette) -> Option<Element<'a, Msg>> {
    let (first, others) = state.replace.split_first()?;
    let look = Look::new(p);
    let mut consequence = format!(
        "at {} differs from Dawsha's copy. Replacing it loses what you changed in it.",
        first.display()
    );
    for other in others {
        consequence.push_str(&format!(" The same goes for {}.", other.display()));
    }
    Some(ui::dialog_layer(
        &look,
        ui::confirm(
            &look,
            ui::Verb::Overwrite,
            "file",
            "SKILL.md",
            &consequence,
            Msg::ConfirmReplaceSkill,
            Msg::CancelReplaceSkill,
        ),
    ))
}
