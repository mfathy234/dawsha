//! Renders the collections, folders and requests of the HTTP side column.

use crate::app::http::folders::FolderMsg;
use crate::app::http::tree_ops::TreeMsg;
use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, stack, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn ids(value: &Value) -> Vec<&str> {
    value
        .get("order")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

#[path = "http_tree_drag.rs"]
mod drag;

struct Tree<'a, 'b> {
    state: &'b HttpState,
    look: &'b Look,
    needle: String,
    rows: Vec<Element<'a, Msg>>,
}

/// The whole tree, or the hint shown when there is no collection yet.
pub(super) fn tree<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let collections = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    if collections.is_empty() {
        return empty(look);
    }
    let mut tree = Tree {
        state,
        look,
        needle: state.search.trim().to_lowercase(),
        rows: Vec::new(),
    };
    for collection in collections {
        tree.collection(collection);
    }
    if tree.rows.is_empty() {
        return container(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            "Nothing matches.",
        ))
        .padding(ui::tokens::SP2)
        .into();
    }
    ui::hover_area(
        column(tree.rows).spacing(ui::tokens::SP_H),
        Msg::Http(HttpMsg::HoverKeyValue(None)),
        Msg::Http(HttpMsg::Tree(TreeMsg::Left)),
    )
}

fn empty<'a>(look: &Look) -> Element<'a, Msg> {
    container(
        column![
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "No collections yet. Make one to keep requests together, or paste a curl into the URL bar.",
            ),
            row![
                ui::btn(look, Kind::Default, "New collection")
                    .icon(ui::icons::PLUS)
                    .size(Size::Sm)
                    .on_press(Msg::Http(HttpMsg::AddCollection)),
                ui::btn(look, Kind::Ghost, "Import…")
                    .size(Size::Sm)
                    .on_press(Msg::Http(HttpMsg::ToggleMenu(Some(HttpMenu::Import)))),
            ]
            .spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP3),
    )
    .padding(ui::tokens::SP2)
    .into()
}

impl<'a> Tree<'a, '_> {
    fn request_matches(&self, request: &Value) -> bool {
        self.needle.is_empty()
            || ["name", "url"].iter().any(|key| {
                text(request, key).is_some_and(|value| value.to_lowercase().contains(&self.needle))
            })
    }

    fn any_match(&self, collection: &Value, order: &[&str], depth: usize) -> bool {
        self.needle.is_empty()
            || order.iter().any(|id| {
                if let Some(folder) = collection["folders"].get(id) {
                    depth < 16 && self.any_match(collection, &ids(folder), depth + 1)
                } else {
                    collection["requests"]
                        .get(id)
                        .is_some_and(|request| self.request_matches(request))
                }
            })
    }

    fn collection(&mut self, collection: &Value) {
        let Some(id) = text(collection, "id") else {
            return;
        };
        let mut order = ids(collection);
        if order.is_empty() {
            order = collection["requests"]
                .as_object()
                .into_iter()
                .flat_map(|items| items.keys().map(String::as_str))
                .collect();
        }
        if !self.any_match(collection, &order, 0) {
            return;
        }
        let open = !self.needle.is_empty()
            || self
                .state
                .expanded_collections
                .iter()
                .any(|item| item == id);
        let menu = vec![
            (
                "New request",
                HttpMsg::SelectCollectionAndAddRequest(id.to_owned()),
            ),
            (
                "New folder",
                HttpMsg::Folder(FolderMsg::New(id.to_owned(), None)),
            ),
            (
                "Rename collection…",
                HttpMsg::Folder(FolderMsg::Rename(id.to_owned(), None)),
            ),
            (
                "Duplicate collection",
                HttpMsg::DuplicateCollectionId(id.to_owned()),
            ),
            (
                "Delete collection…",
                HttpMsg::AskDeleteCollectionId(id.to_owned()),
            ),
        ];
        self.branch(
            id,
            id,
            text(collection, "name").unwrap_or("Collection"),
            open,
            0,
            menu,
        );
        if open {
            self.children(collection, id, &order, 1);
        }
    }

    fn branch(
        &mut self,
        collection_id: &str,
        id: &str,
        name: &str,
        open: bool,
        depth: usize,
        menu: Vec<(&'static str, HttpMsg)>,
    ) {
        let chevron = if open {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_RIGHT
        };
        let label = http_kit::elided(
            self.look,
            Role::Body,
            Ink::Text,
            (depth == 0).then(ui::fonts::ui_medium),
            name,
        );
        let content = row![ui::icon_sized(chevron, 12.0, self.look.p.text3), label,]
            .spacing(6)
            .align_y(Vertical::Center);
        let base = self.draggable(collection_id, id, content.into(), false, indent(depth));
        let row = self.with_menu(base, id, menu);
        self.rows.push(row);
    }

    fn children(&mut self, collection: &Value, collection_id: &str, order: &[&str], depth: usize) {
        for id in order {
            if let Some(folder) = collection["folders"].get(id) {
                let order = ids(folder);
                if depth > 16 || !self.any_match(collection, &order, depth) {
                    continue;
                }
                // Folders start open: their id is listed only while folded.
                let open = !self.needle.is_empty()
                    || !self
                        .state
                        .expanded_collections
                        .iter()
                        .any(|item| item == id);
                self.branch(
                    collection_id,
                    id,
                    text(folder, "name").unwrap_or("Folder"),
                    open,
                    depth,
                    vec![
                        (
                            "New request",
                            HttpMsg::Tree(TreeMsg::NewIn(
                                collection_id.to_owned(),
                                (*id).to_owned(),
                            )),
                        ),
                        (
                            "New folder",
                            HttpMsg::Folder(FolderMsg::New(
                                collection_id.to_owned(),
                                Some((*id).to_owned()),
                            )),
                        ),
                        (
                            "Rename folder…",
                            HttpMsg::Folder(FolderMsg::Rename(
                                collection_id.to_owned(),
                                Some((*id).to_owned()),
                            )),
                        ),
                        (
                            "Delete folder…",
                            HttpMsg::Folder(FolderMsg::AskDelete(
                                collection_id.to_owned(),
                                (*id).to_owned(),
                            )),
                        ),
                    ],
                );
                if open {
                    self.children(collection, collection_id, &order, depth + 1);
                }
            } else if let Some(request) = collection["requests"].get(id) {
                if self.request_matches(request) {
                    self.request(collection_id, id, request, depth);
                }
            }
        }
    }

    fn request(&mut self, collection_id: &str, id: &str, request: &Value, depth: usize) {
        let method = match text(request, "kind") {
            Some("websocket") => "WS",
            Some("graphql") => "GQL",
            _ => text(request, "method").unwrap_or("GET"),
        };
        let name = text(request, "name").unwrap_or("Request");
        let selected = self.state.request_tab_id.as_deref() == Some(id);
        let content = row![
            container(http_kit::method_word(self.look, method))
                .width(Length::Fixed(36.0))
                .align_x(Horizontal::Right),
            container(http_kit::elided(
                self.look,
                Role::Body,
                Ink::Text,
                None,
                name
            ))
            .width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        let examples = request["examples"].as_array().map_or(0, Vec::len);
        let content = content.push((examples > 0).then(|| {
            ui::line(
                self.look,
                Role::Caption,
                Ink::Text3,
                format!("{examples} ex"),
            )
        }));
        let base = self.draggable(collection_id, id, content.into(), selected, indent(depth));
        let menu = vec![
            (
                "Open",
                HttpMsg::SelectRequestInCollection(collection_id.to_owned(), id.to_owned()),
            ),
            ("Duplicate", HttpMsg::DuplicateRequest(id.to_owned())),
            (
                "Rename request…",
                HttpMsg::Tree(TreeMsg::RenameRequest(
                    collection_id.to_owned(),
                    id.to_owned(),
                )),
            ),
            (
                "Delete request…",
                HttpMsg::AskDeleteRequestId(id.to_owned()),
            ),
        ];
        let row = self.with_menu(base, id, menu);
        self.rows.push(row);
    }

    /// Adds the "more" button over the end of a row, while the pointer is on it or it is open.
    fn with_menu(
        &self,
        base: Element<'a, Msg>,
        id: &str,
        menu: Vec<(&'static str, HttpMsg)>,
    ) -> Element<'a, Msg> {
        if menu.is_empty() {
            return base;
        }
        let key = format!("tree:{id}");
        let open = self.state.request_menu.as_deref() == Some(id);
        let shown = open || self.state.hovered_key_value.as_deref() == Some(key.as_str());
        let trailing: Element<'a, Msg> = if shown {
            let popup = open.then(|| {
                let items = menu
                    .into_iter()
                    .map(|(label, message)| {
                        ui::menu_item(
                            self.look,
                            ui::Lead::None,
                            label,
                            None,
                            false,
                            Some(Msg::Http(message)),
                        )
                    })
                    .collect();
                ui::menu(self.look, 200.0, items)
            });
            let anchor = ui::icon_btn(
                self.look,
                ui::icons::MORE,
                "Actions",
                ui::IconSize::Sm,
                open,
                Some(Msg::Http(HttpMsg::ToggleRequestMenu(
                    (!open).then(|| id.to_owned()),
                ))),
            );
            ui::hung_menu(anchor, popup, Msg::Http(HttpMsg::ToggleRequestMenu(None)))
        } else {
            Space::new().into()
        };
        let layered = stack![
            base,
            container(trailing)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Right)
                .align_y(Vertical::Center)
                .padding(Padding {
                    right: ui::tokens::SP_H,
                    ..Padding::ZERO
                }),
        ];
        let row = ui::hover_area(
            layered,
            Msg::Http(HttpMsg::HoverKeyValue(Some(key))),
            Msg::Http(HttpMsg::HoverKeyValue(None)),
        );
        mouse_area(row)
            .on_right_press(Msg::Http(HttpMsg::ToggleRequestMenu(Some(id.to_owned()))))
            .into()
    }
}

fn indent(depth: usize) -> f32 {
    ui::tokens::SP2 + 14.0 * u8::try_from(depth).map_or(8.0, f32::from)
}
