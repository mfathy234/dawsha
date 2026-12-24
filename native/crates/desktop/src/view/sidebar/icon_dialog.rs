//! The "Icon for …" dialog.

use super::rows::send;
use crate::app::project_care::ProjectMsg;
use crate::app::project_icon_dialog::{IconDraft, IconMsg, IconTab, LETTERS_ID};
use crate::app::sidebar::SidebarMsg;
use crate::app::Msg;
use crate::frame::model::PROJECT_COLORS;
use crate::ui::project_icon::{Content, SYMBOLS};
use crate::ui::{self, Ink, Kind, Look, ProjectFace, Role};
use iced::widget::{column, container, row, Row};
use iced::{Alignment, Element};

/// The preview's side.
const PREVIEW: f32 = 44.0;
/// Room for the eight symbols in one line.
const WIDTH: f32 = 384.0;

fn act(msg: IconMsg) -> Msg {
    send(SidebarMsg::Project(ProjectMsg::Icon(msg)))
}

fn preview<'a>(look: &Look, content: Content, color: u32) -> Element<'a, Msg> {
    let face = ProjectFace { content, color };
    ui::project_face(look, &face, PREVIEW, 1.0)
}

fn tabs<'a>(look: &Look, current: IconTab) -> Element<'a, Msg> {
    let choices = [
        ("Letters", IconTab::Letters),
        ("Symbol", IconTab::Symbol),
        ("Picture", IconTab::Picture),
    ];
    let items = choices
        .into_iter()
        .map(|(label, tab)| ui::segment(label, current == tab, act(IconMsg::Tab(tab))))
        .collect();
    ui::segmented(look, ui::SegStyle::Soft, false, items)
}

fn letters<'a>(look: &Look, draft: &IconDraft) -> Element<'a, Msg> {
    let field = ui::field(look, "AB", draft.letters.clone())
        .on_input(|typed| act(IconMsg::Letters(typed)))
        .on_submit(act(IconMsg::Save))
        .id(LETTERS_ID.into());
    let shown = Content::Letters(draft.letters.clone());
    row![preview(look, shown, draft.color), field]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center)
        .into()
}

fn symbols<'a>(look: &Look, draft: &IconDraft) -> Element<'a, Msg> {
    Row::with_children(SYMBOLS.iter().map(|&(name, icon)| {
        let chosen = draft.symbol == name;
        let pick = act(IconMsg::Symbol(name));
        ui::project_icon::symbol_choice(look, icon, draft.color, chosen, pick)
    }))
    .spacing(ui::tokens::SP1)
    .into()
}

fn picture<'a>(look: &Look, draft: &IconDraft) -> Element<'a, Msg> {
    let choose = ui::btn(look, Kind::Default, "Choose image…")
        .size(ui::Size::Sm)
        .on_press(act(IconMsg::Browse));
    let shown: Element<'a, Msg> = match &draft.picture {
        Some(found) => preview(look, Content::Picture(found.clone()), draft.color),
        None => ui::line(look, Role::Secondary, Ink::Text3, "No picture found").into(),
    };
    row![shown, choose]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center)
        .into()
}

/// The dialog for `draft`.
pub(super) fn icon_dialog<'a>(look: &Look, draft: &IconDraft) -> Element<'a, Msg> {
    let part = match draft.tab {
        IconTab::Letters => letters(look, draft),
        IconTab::Symbol => symbols(look, draft),
        IconTab::Picture => picture(look, draft),
    };
    let swatches = Row::with_children(PROJECT_COLORS.iter().map(|&choice| {
        let pick = act(IconMsg::Colour(choice));
        ui::tags::color_dot(look, choice, choice == draft.color, pick)
    }))
    .spacing(ui::tokens::SP1);
    let part = container(part)
        .height(PREVIEW)
        .align_y(iced::alignment::Vertical::Center);
    // A picture has its own colours; the row keeps its place so the dialog does not jump.
    let swatches: Element<'a, Msg> = if draft.tab == IconTab::Picture {
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            "PNG, SVG, ICO, JPG or WebP",
        )
        .into()
    } else {
        swatches.into()
    };
    let swatches = container(swatches)
        .height(ui::tokens::H_SM)
        .align_y(iced::alignment::Vertical::Center);
    let body = column![tabs(look, draft.tab), part, swatches].spacing(ui::tokens::SP4);
    let ready = draft.tab != IconTab::Picture || draft.picture.is_some();
    let found = draft.found.is_some().then(|| {
        ui::btn(look, Kind::Ghost, "Use the found icon")
            .on_press(act(IconMsg::UseFound))
            .into()
    });
    let own: [Element<'a, Msg>; 2] = [
        ui::btn(look, Kind::Default, "Cancel")
            .on_press(send(SidebarMsg::Cancel))
            .into(),
        ui::btn(look, Kind::Primary, "Save")
            .on_press_maybe(ready.then(|| act(IconMsg::Save)))
            .into(),
    ];
    let actions = found.into_iter().chain(own).collect();
    let title = format!("Icon for {}", ui::fit_text(&draft.name, 28));
    let frame = ui::dialog::dialog_frame_sized(look, title, body.into(), actions, WIDTH);
    ui::dialog::dialog_layer(look, frame)
}
