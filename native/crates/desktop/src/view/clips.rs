//! The Clipboard history panel under the top bar, and the confirmations of its delete and clear.

use crate::app::clips::{ClipAsk, ClipsMsg, PANEL_ROWS};
use crate::app::{App, Msg};
use crate::clipboard_history::{clip_name, ClipItem, ClipPage};
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, IconSize, Kind, Lead, Look, SegStyle, Size, Verb};
use crate::updates::format_ago;
use iced::alignment::Vertical;
use iced::widget::row;
use iced::Element;

pub(super) fn clips_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let pinned_only = app.clips.pinned_only;
    let page = match app.clips.history.as_ref() {
        Some(history) => history.page(&app.clips.query, pinned_only, 0, PANEL_ROWS),
        None => ClipPage::default(),
    };
    let unpinned = page.all - page.pinned;
    let mut items: Vec<Element<'_, Msg>> = vec![
        ui::menu_group(&look, "Clipboard history"),
        ui::field(&look, "Search clipboard history", app.clips.query.clone())
            .search()
            .compact()
            .on_input(|query| Msg::Clips(ClipsMsg::Search(query)))
            .into(),
        ui::segmented(
            &look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment(
                    "Recent",
                    !pinned_only,
                    Msg::Clips(ClipsMsg::ShowPinned(false)),
                ),
                ui::segment(
                    "Pinned",
                    pinned_only,
                    Msg::Clips(ClipsMsg::ShowPinned(true)),
                ),
            ],
        ),
    ];
    if page.items.is_empty() {
        let sentence = if !app.clips.query.is_empty() {
            "No matching clips"
        } else if pinned_only {
            "Nothing is pinned."
        } else {
            "Text you copy in Dawsha appears here."
        };
        items.push(ui::empty_line(&look, sentence));
    }
    let now = crate::services_ui::now_millis();
    items.extend(page.items.iter().map(|item| clip_row(&look, item, now)));
    if page.total > page.items.len() {
        items.push(ui::empty_line(
            &look,
            format!(
                "Showing {} of {}. Search to find more.",
                page.items.len(),
                page.total
            ),
        ));
    }
    items.push(ui::menu_separator(&look));
    let clear: Element<'_, Msg> = ui::btn(&look, Kind::Ghost, "Clear unpinned")
        .size(Size::Sm)
        .on_press_maybe((unpinned > 0).then_some(Msg::Clips(ClipsMsg::AskClear)))
        .into();
    items.push(clear);
    ui::popup_layer(
        ui::menu(&look, 400.0, items),
        Anchor::TopEnd(ui::tokens::SP4),
        Msg::Clips(ClipsMsg::Toggle),
    )
}

/// One clip: its first line, its kind and age, and the Paste, Copy and Delete actions.
fn clip_row(look: &Look, item: &ClipItem, now: i64) -> Element<'static, Msg> {
    let id = item.id.clone();
    let ago = format_ago(item.at.max(0) as u64, now.max(0) as u64);
    let paste: Element<'static, Msg> = ui::btn(look, Kind::Default, "Paste to session")
        .size(Size::Sm)
        .on_press(Msg::Clips(ClipsMsg::Paste(id.clone())))
        .into();
    let actions = row![
        paste,
        ui::icon_btn(
            look,
            icons::PIN,
            if item.pinned { "Unpin" } else { "Pin" },
            IconSize::Sm,
            item.pinned,
            Some(Msg::Clips(ClipsMsg::TogglePin(id.clone()))),
        ),
        ui::icon_btn(
            look,
            icons::COPY,
            "Copy",
            IconSize::Sm,
            false,
            Some(Msg::Clips(ClipsMsg::Copy(id.clone()))),
        ),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Delete",
            IconSize::Sm,
            false,
            Some(Msg::Clips(ClipsMsg::AskDelete(id))),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Vertical::Center);
    ui::list_row(look, clip_name(&item.preview, 60))
        .lead(Lead::Icon(icons::COPY))
        .secondary(format!("{} · {ago}", item.kind.label()))
        .trailing(actions)
        .into()
}

/// The confirmation for a clip delete or the clear of unpinned clips; the names are on the buttons.
pub(super) fn clip_dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    let card = match app.clips.ask.as_ref()? {
        ClipAsk::Delete { name, .. } => ui::confirm(
            &look,
            Verb::Delete,
            "clip",
            name,
            "will be removed from the clipboard history.",
            Msg::Clips(ClipsMsg::ConfirmAsk),
            Msg::Clips(ClipsMsg::CancelAsk),
        ),
        ClipAsk::Clear { count } => {
            let noun = format!(
                "{count} unpinned clip{}",
                if *count == 1 { "" } else { "s" }
            );
            ui::confirm(
                &look,
                Verb::Clear,
                "clipboard history",
                &noun,
                "will be removed. Pinned clips stay.",
                Msg::Clips(ClipsMsg::ConfirmAsk),
                Msg::Clips(ClipsMsg::CancelAsk),
            )
        }
    };
    Some(ui::dialog_layer(&look, card))
}
