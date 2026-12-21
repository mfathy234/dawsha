//! Searchable font selectors built from the shared field, menu, list and chip components.

use super::fonts::FontSlot;
use super::{Element, Kind, Look, Role, Tone};
use crate::font_list::{
    filter_arabic, filter_monospace, group_families, no_match_message, FontFamily,
};
use iced::widget::{column, container, row};
use iced::Length;

/// The current state and filtered source of a font menu.
pub struct MenuData<'a> {
    /// Font setting shown by this menu.
    pub slot: FontSlot,
    /// Available families; `None` while the system list is loading.
    pub families: Option<&'a [FontFamily]>,
    /// Whether the system font list is being read.
    pub loading: bool,
    /// Current case-insensitive search text.
    pub query: &'a str,
    /// Saved family name currently selected.
    pub selected: &'a str,
    /// Whether non-monospaced code families are shown.
    pub show_all: bool,
}

/// Messages emitted by the searchable font menu.
pub struct MenuActions<'a, M> {
    /// Search text changed.
    pub on_search: Box<dyn Fn(String) -> M + 'a>,
    /// A font family was picked.
    pub on_select: Box<dyn Fn(String) -> M + 'a>,
    /// Show-all setting changed.
    pub on_show_all: Box<dyn Fn(bool) -> M + 'a>,
    /// Clear search was pressed.
    pub on_clear: M,
}

/// A font selector button labelled with the selected family in its own face.
pub fn select<'a, M: Clone + 'a>(
    look: &Look,
    name: &str,
    expanded: bool,
    on_press: M,
) -> Element<'a, M> {
    let displayed = display_name(name);
    let family = actual_family(name);
    let chevron = if expanded { "⌃" } else { "⌄" };
    super::btn(look, Kind::Default, format!("{displayed}  {chevron}"))
        .font(super::fonts::named_font(family))
        .on_press(on_press)
        .into()
}

/// The searchable menu content for one selector.
pub fn menu<'a, M: Clone + 'a>(
    look: &Look,
    data: MenuData<'_>,
    actions: MenuActions<'a, M>,
) -> Element<'a, M> {
    let MenuData {
        slot,
        families,
        loading,
        query,
        selected,
        show_all,
    } = data;
    let MenuActions {
        on_search,
        on_select,
        on_show_all,
        on_clear,
    } = actions;
    let mut items = vec![super::field(look, "Search fonts", query)
        .search()
        .on_input(on_search)
        .into()];
    if slot == FontSlot::Code {
        items.push(
            row![
                super::t(look, Role::Secondary, "Show all fonts"),
                super::toggle(look, show_all, on_show_all)
            ]
            .spacing(super::tokens::SP2)
            .align_y(iced::alignment::Vertical::Center)
            .into(),
        );
    }
    if loading {
        items.push(super::loading(look, "Reading installed fonts…"));
    } else if let Some(families) = families {
        let filtered = match slot {
            FontSlot::Code => filter_monospace(families, show_all),
            FontSlot::Arabic => filter_arabic(families),
            FontSlot::Interface => families.to_vec(),
        };
        let groups = group_families(&filtered, query);
        let mut matches = 0_usize;
        for group in groups {
            if group.fonts.is_empty() {
                continue;
            }
            items.push(super::menu_group(look, group.label));
            for font in group.fonts {
                matches += 1;
                let mut trailing: Vec<Element<'a, M>> = Vec::new();
                if font.name == slot.default_name() {
                    trailing.push(
                        super::chip(look, Tone::Muted, "default")
                            .size(super::ChipSize::Sm)
                            .into(),
                    );
                }
                if slot == FontSlot::Code && !font.monospaced {
                    trailing.push(
                        super::chip(look, Tone::Needs, "Not monospaced")
                            .size(super::ChipSize::Sm)
                            .into(),
                    );
                }
                let message = on_select(display_name(&font.name).to_string());
                items.push(
                    super::list_row(look, display_name(&font.name))
                        .font(super::fonts::named_font(actual_family(&font.name)))
                        .selected(font.name.eq_ignore_ascii_case(selected))
                        .trailing(row(trailing).spacing(super::tokens::SP1).wrap())
                        .on_press(message)
                        .into(),
                );
            }
        }
        if matches == 0 {
            items.push(super::empty_line(look, no_match_message(query)));
            if !query.is_empty() {
                items.push(
                    super::btn(look, Kind::Default, "Clear search")
                        .on_press(on_clear)
                        .into(),
                );
            }
        }
    }
    let body = column(items).spacing(super::tokens::SP1);
    let list = container(super::scroll(look, body)).height(Length::Fixed(280.0));
    super::menu(look, 380.0, vec![list.into()])
}

/// The label shown for a family (the bundled Arabic font is already named "Dawsha Arabic").
pub fn display_name(name: &str) -> &str {
    name
}

/// The family name iced uses for a label.
pub fn actual_family(name: &str) -> &str {
    name
}
