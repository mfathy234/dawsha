//! The Clipboard history panel under the top bar, and the confirmations of its delete and clear.

use crate::app::clips::{ClipAsk, ClipsMsg, PANEL_ROWS};
use crate::app::{App, Msg};
use crate::clipboard_history::{clip_name, ClipItem, ClipPage};
use crate::theme::Palette;
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, SegStyle, Size, Verb};
use crate::updates::format_ago;
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

/// The most of a clip's text a row shows.
const TEXT_CHARS: usize = 200;
/// About what one clip takes, and the most the list takes before it scrolls.
const ROW_ROOM: f32 = 104.0;
const LIST_HEIGHT: f32 = 420.0;
/// The heading, search, tabs and Clear under the top bar, around the list.
const CHROME: f32 = 190.0;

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
        inset(
            ui::field(&look, "Search clipboard history", app.clips.query.clone())
                .search()
                .compact()
                .on_input(|query| Msg::Clips(ClipsMsg::Search(query))),
        ),
        inset(ui::segmented(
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
        )),
    ];
    if page.items.is_empty() {
        let sentence = if !app.clips.query.is_empty() {
            "No matching clips"
        } else if pinned_only {
            "Nothing is pinned."
        } else {
            "Text you copy in Dawsha appears here."
        };
        items.push(inset(ui::empty_line(&look, sentence)));
    }
    let now = crate::services_ui::now_millis();
    let mut rows: Vec<Element<'_, Msg>> = page
        .items
        .iter()
        .map(|item| clip_row(&look, item, now))
        .collect();
    if page.total > page.items.len() {
        rows.push(ui::empty_line(
            &look,
            format!(
                "Showing {} of {}. Search to find more.",
                page.items.len(),
                page.total
            ),
        ));
    }
    if !rows.is_empty() {
        let room = (app.window.height - app.top_height() - CHROME).min(LIST_HEIGHT);
        let height = (page.items.len() as f32 * ROW_ROOM).min(room);
        let list = ui::scroll(&look, column(rows));
        items.push(container(list).height(Length::Fixed(height)).into());
    }
    items.push(ui::menu_separator(&look));
    let clear: Element<'_, Msg> = ui::btn(&look, Kind::Ghost, "Clear unpinned")
        .size(Size::Sm)
        .on_press_maybe((unpinned > 0).then_some(Msg::Clips(ClipsMsg::AskClear)))
        .into();
    items.push(clear);
    ui::popup_layer(
        ui::menu(&look, 400.0, items),
        super::menus::tool_anchor(app, 2.0 * ui::tokens::H_MD + 3.0 * ui::tokens::SP1),
        Msg::Clips(ClipsMsg::Toggle),
    )
}

/// Lines a control up with the panel's title, with a little air around it.
fn inset<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .padding([ui::tokens::SP1, ui::tokens::SP3])
        .into()
}

/// One clip: its kind and age with Pin, Copy and Delete, its text, and Paste.
fn clip_row(look: &Look, item: &ClipItem, now: i64) -> Element<'static, Msg> {
    let id = item.id.clone();
    let ago = format_ago(item.at.max(0) as u64, now.max(0) as u64);
    let meta = row![
        ui::t(look, Role::Label, item.kind.label()),
        ui::tc(look, Role::Caption, Ink::Text3, ago),
        Space::new().width(Length::Fill),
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
            Some(Msg::Clips(ClipsMsg::AskDelete(id.clone()))),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    let well = look.p.well;
    let words = ui::t(look, Role::MonoSm, clip_name(&item.preview, TEXT_CHARS)).width(Length::Fill);
    let text = ui::sessions::block(words, well, ui::tokens::R_CONTROL).padding(ui::tokens::SP2);
    let paste = ui::btn(look, Kind::Default, "Paste to session")
        .size(Size::Sm)
        .on_press(Msg::Clips(ClipsMsg::Paste(id)));
    container(column![meta, text, paste].spacing(ui::tokens::SP1))
        .padding([ui::tokens::SP2, ui::tokens::SP2])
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
