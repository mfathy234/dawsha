//! The dialog that names, renames or deletes a saved prompt.

use crate::app::saved_prompts::SavedMsg;
use crate::app::{App, Msg};
use crate::saved_prompts::Ask;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Verb};
use iced::widget::column;
use iced::Element;

pub(super) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let state = app.saved_dialog.as_ref()?;
    let look = Look::new(p);
    let cancel = Msg::Saved(SavedMsg::Cancel);
    let confirm = Msg::Saved(SavedMsg::Confirm);
    let name_of = |id: &str| {
        let found = app.settings.saved_prompts.iter().find(|p| p.id == id);
        found.map(|p| p.name.clone())
    };
    let (title, action) = match &state.ask {
        Ask::Delete { id } => {
            let name = name_of(id)?;
            let question = ui::confirm(
                &look,
                Verb::Delete,
                "saved prompt",
                &name,
                "will be removed from the / list in every chat. This cannot be undone.",
                confirm,
                cancel,
            );
            return Some(ui::dialog_layer(&look, question));
        }
        Ask::Rename { id } => (format!("Rename \u{200E}“{}”", name_of(id)?), "Rename"),
        Ask::Save { .. } => ("Save prompt".to_string(), "Save"),
    };
    let input = ui::field(&look, "Name", state.name.clone())
        .label("Name")
        .on_input(|name| Msg::Saved(SavedMsg::Name(name)))
        .on_submit(confirm.clone());
    let mut body = column![input].spacing(ui::tokens::SP2);
    if let Some(error) = &state.error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let frame = ui::dialog_frame(
        &look,
        title,
        body.into(),
        vec![
            ui::btn(&look, Kind::Default, "Cancel")
                .on_press(cancel)
                .into(),
            ui::btn(&look, Kind::Primary, action)
                .on_press(confirm)
                .into(),
        ],
    );
    Some(ui::dialog_layer(&look, frame))
}
