//! Renders the collection and request tree in the HTTP side pane.

use crate::app::Msg;
use crate::ui::{self, Look};
use iced::widget::{column, row};
use serde_json::Value;

struct TreeContext<'a> {
    collection: &'a Value,
    selected_id: Option<&'a str>,
    search: &'a str,
    request_menu: Option<&'a str>,
    look: &'a Look,
}

/// Builds ordered rows for the selected collection, including nested folders.
pub(super) fn collection_rows(
    collection: &Value,
    search: &str,
    selected_id: Option<&str>,
    request_menu: Option<&str>,
    look: &Look,
) -> iced::widget::Column<'static, Msg> {
    let rows = column![].spacing(ui::tokens::SP1);
    let mut order = collection
        .get("order")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if order.is_empty() {
        order.extend(
            collection
                .get("requests")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|items| items.keys().cloned()),
        );
    }
    let context = TreeContext {
        collection,
        selected_id,
        search,
        request_menu,
        look,
    };
    append_tree_rows(rows, &order, 0, &context)
}

fn append_tree_rows(
    mut rows: iced::widget::Column<'static, Msg>,
    order: &[String],
    depth: usize,
    context: &TreeContext<'_>,
) -> iced::widget::Column<'static, Msg> {
    let folders = context.collection.get("folders").and_then(Value::as_object);
    let requests = context
        .collection
        .get("requests")
        .and_then(Value::as_object);
    let needle = context.search.to_lowercase();
    for id in order {
        if let Some(folder) = folders.and_then(|items| items.get(id)) {
            let name = folder
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Folder");
            if name.to_lowercase().contains(&needle) {
                rows = rows.push(
                    ui::list_row(context.look, format!("{}{}", "  ".repeat(depth), name))
                        .light()
                        .compact()
                        .lead(ui::Lead::Icon(ui::icons::FOLDER)),
                );
            }
            let children = folder
                .get("order")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            rows = append_tree_rows(rows, &children, depth.saturating_add(1), context);
        } else if let Some(request) = requests.and_then(|items| items.get(id)) {
            let name = request
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Request");
            if !name.to_lowercase().contains(&needle) {
                continue;
            }
            let method = request
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("GET");
            let method_chip = ui::method_chip(context.look, method.to_owned()).into();
            rows = rows.push(
                row![
                    ui::list_row(context.look, format!("{}{}", "  ".repeat(depth), name))
                        .light()
                        .compact()
                        .lead(ui::Lead::Element(method_chip))
                        .selected(context.selected_id == Some(id.as_str()))
                        .on_press(Msg::Http(crate::app::http::HttpMsg::SelectRequest(
                            id.clone(),
                        ))),
                    ui::icon_btn(
                        context.look,
                        ui::icons::MORE,
                        "Request actions",
                        ui::IconSize::Sm,
                        context.request_menu == Some(id.as_str()),
                        Some(Msg::Http(crate::app::http::HttpMsg::ToggleRequestMenu(
                            if context.request_menu == Some(id.as_str()) {
                                None
                            } else {
                                Some(id.clone())
                            },
                        )))
                    )
                ]
                .spacing(ui::tokens::SP1)
                .align_y(iced::Alignment::Center),
            );
            if context.request_menu == Some(id.as_str()) {
                rows = rows.push(
                    row![
                        ui::btn(context.look, ui::Kind::Default, "Duplicate")
                            .size(ui::Size::Sm)
                            .on_press(Msg::Http(crate::app::http::HttpMsg::DuplicateRequest(
                                id.clone()
                            ),)),
                        ui::btn(context.look, ui::Kind::DangerQuiet, "Delete…")
                            .size(ui::Size::Sm)
                            .on_press(Msg::Http(crate::app::http::HttpMsg::AskDeleteRequestId(
                                id.clone()
                            ),)),
                    ]
                    .spacing(ui::tokens::SP1)
                    .wrap(),
                );
            }
        }
    }
    rows
}
