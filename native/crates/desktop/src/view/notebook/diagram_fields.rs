//! The rows of the simple editors: who says what to whom, or the steps and their arrows.

use crate::app::notebook::diagrams::{self, DiagramMsg, EditorMenu, Pick};
use crate::app::notebook::NotebookMsg;
use crate::app::Msg;
use crate::diagram_edit::{pointing_at, used, RowChange};
use crate::diagram_rows::{Flow, Node, Person, Rows, Sequence, Shape, Step};
use crate::ui::tokens::{SP1, SP2, SP3};
use crate::ui::{self, diagram_kit, icons, IconSize, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length, Padding};

const MENU: f32 = 220.0;
const SHAPE: f32 = 130.0;
const LABEL: f32 = 92.0;
const SHAPES: [(Shape, &str); 3] = [
    (Shape::Step, "Step"),
    (Shape::Question, "Question"),
    (Shape::Round, "Start or end"),
];

type El = Element<'static, Msg>;

fn send(message: DiagramMsg) -> Msg {
    Msg::Notebook(NotebookMsg::Diagram(message))
}

fn change(change: RowChange) -> Msg {
    send(DiagramMsg::Row(change))
}

fn tool(look: &Look, icon: icons::Icon, tip: &'static str, press: Option<Msg>) -> El {
    ui::icon_btn(look, icon, tip, IconSize::Sm, false, press)
}

fn small(look: &Look, icon: icons::Icon, tip: &'static str, press: Option<RowChange>) -> El {
    tool(look, icon, tip, press.map(change))
}

fn words(
    look: &Look,
    hint: &str,
    value: &str,
    on: impl Fn(String) -> RowChange + 'static,
) -> ui::field::Field<'static, Msg> {
    ui::field(look, hint.to_string(), value.to_string()).on_input(move |text| change(on(text)))
}

/// A field whose value is picked from a list.
fn picker(
    look: &Look,
    menu: Option<EditorMenu>,
    pick: Pick,
    chosen: String,
    options: Vec<(String, RowChange)>,
) -> El {
    let open = menu == Some(EditorMenu::Pick(pick));
    let toggle = send(DiagramMsg::Menu((!open).then_some(EditorMenu::Pick(pick))));
    let anchor = ui::select::card_chooser(look, ui::fit_text(&chosen, 18), open, toggle);
    let list = open.then(|| {
        let rows = options
            .into_iter()
            .map(|(name, to)| ui::note_menu_row(look, None, name, "", change(to)))
            .collect();
        ui::dropdown_panel(look, MENU, rows)
    });
    ui::dropdown(anchor, list, send(DiagramMsg::Menu(None)))
}

fn heading(look: &Look, title: &'static str, hint: &'static str) -> El {
    row![
        ui::t(look, Role::SectionTitle, title),
        ui::tc(look, Role::Secondary, Ink::Text3, hint),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

fn adder(look: &Look, label: &'static str, press: Option<RowChange>) -> El {
    ui::btn(look, Kind::Ghost, label)
        .size(Size::Sm)
        .icon(icons::PLUS)
        .on_press_maybe(press.map(change))
        .into()
}

/// Up, down and remove, the ends of the list having no further to go.
fn moves(
    look: &Look,
    at: usize,
    count: usize,
    by: fn(usize, isize) -> RowChange,
    remove: Option<RowChange>,
) -> [El; 3] {
    let up = (at > 0).then(|| by(at, -1));
    let down = (at + 1 < count).then(|| by(at, 1));
    [
        small(look, icons::CHEVRON_UP, "Move up", up),
        small(look, icons::CHEVRON_DOWN, "Move down", down),
        small(look, icons::CLOSE, "Remove", remove),
    ]
}

fn person(look: &Look, rows: &Sequence, at: usize, person: &Person) -> El {
    let (icon, tip) = match person.actor {
        true => (icons::PERSON, "Drawn as a person"),
        false => (icons::BOX, "Drawn as a box"),
    };
    let free = (!used(rows, &person.id)).then_some(RowChange::PersonRemove(at));
    let [up, down, remove] = moves(look, at, rows.people.len(), RowChange::PersonMove, free);
    let name = words(look, "Name", &person.name, move |name| {
        RowChange::PersonName(at, name)
    })
    .bare()
    .id(diagrams::row_id(diagrams::PERSON, at));
    row![
        small(look, icon, tip, Some(RowChange::PersonKind(at))),
        name,
        up,
        down,
        remove,
    ]
    .spacing(SP1)
    .align_y(Vertical::Center)
    .into()
}

fn name_of(rows: &Sequence, id: &str) -> String {
    let held = rows.people.iter().find(|p| p.id == id);
    held.map(|p| p.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Someone".to_string())
}

/// A picker of one of the people.
fn who(
    look: &Look,
    rows: &Sequence,
    menu: Option<EditorMenu>,
    pick: Pick,
    id: &str,
    to: impl Fn(String) -> RowChange,
) -> El {
    let options = rows
        .people
        .iter()
        .map(|p| (name_of(rows, &p.id), to(p.id.clone())))
        .collect();
    picker(look, menu, pick, name_of(rows, id), options)
}

fn ends(look: &Look, rows: &Sequence, menu: Option<EditorMenu>, at: usize, step: &Step) -> El {
    let line = match step {
        Step::Message {
            from, to, dashed, ..
        } => {
            let kind = |icon, dash: bool| {
                ui::segment("", *dashed == dash, change(RowChange::Dashed(at, dash))).lead(icon)
            };
            let kinds = vec![kind(icons::ARROW, false), kind(icons::ARROW_DASHED, true)];
            row![
                who(look, rows, menu, Pick::From(at), from, |id| {
                    RowChange::From(at, id)
                }),
                ui::icon_sized(icons::ARROW, 14.0, look.p.text3),
                who(look, rows, menu, Pick::To(at), to, |id| RowChange::To(
                    at, id
                )),
                ui::segmented(look, ui::SegStyle::Soft, true, kinds),
            ]
        }
        Step::Note { over, .. } => {
            let first = over.first().map_or("", String::as_str);
            let last = over.last().map_or("", String::as_str);
            row![
                ui::tc(look, Role::Secondary, Ink::Text3, "Note over"),
                who(look, rows, menu, Pick::NoteFrom(at), first, |id| {
                    RowChange::NoteFrom(at, id)
                }),
                ui::tc(look, Role::Secondary, Ink::Text3, "to"),
                who(look, rows, menu, Pick::NoteTo(at), last, |id| {
                    RowChange::NoteTo(at, id)
                }),
            ]
        }
    };
    line.spacing(SP1).align_y(Vertical::Center).into()
}

fn step(look: &Look, rows: &Sequence, menu: Option<EditorMenu>, at: usize, step: &Step) -> El {
    let (text, hint) = match step {
        Step::Message { text, .. } => (text, "What is said"),
        Step::Note { text, .. } => (text, "The note"),
    };
    let remove = Some(RowChange::StepRemove(at));
    let [up, down, remove] = moves(look, at, rows.steps.len(), RowChange::StepMove, remove);
    let field = words(look, hint, text, move |text| RowChange::StepText(at, text))
        .on_card()
        .id(diagrams::row_id(diagrams::STEP, at));
    let under = row![field, up, down, remove]
        .spacing(SP1)
        .align_y(Vertical::Center);
    diagram_kit::row_card(
        look,
        column![ends(look, rows, menu, at, step), under].spacing(SP1),
    )
}

fn sequence(look: &Look, rows: &Sequence, menu: Option<EditorMenu>) -> El {
    let somebody = !rows.people.is_empty();
    let mut body = Column::new()
        .spacing(SP1)
        .push(heading(look, "People", "left to right"));
    for (at, held) in rows.people.iter().enumerate() {
        body = body.push(person(look, rows, at, held));
    }
    body = body
        .push(adder(look, "Add a person", Some(RowChange::AddPerson)))
        .push(Space::new().height(SP2))
        .push(heading(look, "Messages", "top to bottom"));
    for (at, held) in rows.steps.iter().enumerate() {
        body = body.push(step(look, rows, menu, at, held));
    }
    let message = somebody.then_some(RowChange::AddMessage);
    let note = somebody.then_some(RowChange::AddNote);
    body.push(
        row![
            adder(look, "Add a message", message),
            adder(look, "Add a note", note),
        ]
        .spacing(SP2),
    )
    .into()
}

fn node_name(node: &Node) -> String {
    match node.text.as_str() {
        "" => "Step".to_string(),
        text => text.to_string(),
    }
}

fn arrows(look: &Look, rows: &Flow, menu: Option<EditorMenu>, at: usize, node: &Node) -> Vec<El> {
    node.arrows
        .iter()
        .enumerate()
        .map(|(arrow, held)| {
            let goes = rows.nodes.iter().find(|n| n.id == held.to);
            let options = rows
                .nodes
                .iter()
                .map(|n| (node_name(n), RowChange::ArrowTo(at, arrow, n.id.clone())))
                .collect();
            let chosen = goes.map_or_else(String::new, node_name);
            let label = words(look, "Label", &held.label, move |label| {
                RowChange::ArrowLabel(at, arrow, label)
            })
            .on_card();
            row![
                ui::icon_sized(icons::ARROW, 14.0, look.p.text3),
                picker(look, menu, Pick::ArrowTo(at, arrow), chosen, options),
                container(label).width(LABEL),
                small(
                    look,
                    icons::CLOSE,
                    "Remove this arrow",
                    Some(RowChange::ArrowRemove(at, arrow))
                ),
            ]
            .spacing(SP1)
            .align_y(Vertical::Center)
            .into()
        })
        .collect()
}

/// A box that others point at is asked about first, since their arrows go with it.
fn remove_node(rows: &Flow, at: usize) -> Msg {
    match pointing_at(rows, at) {
        0 => change(RowChange::NodeRemove(at)),
        _ => send(DiagramMsg::AskBox(Some(at))),
    }
}

fn node(look: &Look, rows: &Flow, menu: Option<EditorMenu>, at: usize, node: &Node) -> El {
    let shape = SHAPES.iter().find(|(shape, _)| *shape == node.shape);
    let chosen = shape.map_or("Step", |s| s.1).to_string();
    let options = SHAPES
        .iter()
        .map(|(shape, name)| (name.to_string(), RowChange::NodeShape(at, *shape)))
        .collect();
    let field = words(look, "Step", &node.text, move |text| {
        RowChange::NodeText(at, text)
    })
    .on_card()
    .id(diagrams::row_id(diagrams::NODE, at));
    let first = row![
        container(picker(look, menu, Pick::Shape(at), chosen, options)).width(SHAPE),
        field,
        tool(look, icons::CLOSE, "Remove", Some(remove_node(rows, at))),
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    let mut body = column![first].spacing(SP1);
    for arrow in arrows(look, rows, menu, at, node) {
        body = body.push(arrow);
    }
    let more = (rows.nodes.len() > 1).then_some(RowChange::AddArrow(at));
    body = body.push(adder(look, "Arrow from here", more));
    diagram_kit::row_card(look, body)
}

fn flow(look: &Look, rows: &Flow, menu: Option<EditorMenu>) -> El {
    let way = |label: &'static str, across: bool| {
        let press = change(RowChange::Across(across));
        ui::segment(label, rows.across == across, press)
    };
    let ways = vec![way("Down", false), way("Across", true)];
    let head = row![
        ui::t(look, Role::SectionTitle, "Steps"),
        Space::new().width(Length::Fill),
        ui::segmented(look, ui::SegStyle::Soft, true, ways),
    ]
    .align_y(Vertical::Center);
    let mut body = Column::new().spacing(SP1).push(head);
    for (at, held) in rows.nodes.iter().enumerate() {
        body = body.push(node(look, rows, menu, at, held));
    }
    body.push(adder(look, "Add a step", Some(RowChange::AddNode)))
        .into()
}

pub(super) fn pane(look: &Look, rows: &Rows, menu: Option<EditorMenu>) -> El {
    let body = match rows {
        Rows::Sequence(held) => sequence(look, held, menu),
        Rows::Flow(held) => flow(look, held, menu),
    };
    container(body)
        .width(Length::Fill)
        .padding(Padding::ZERO.right(SP3))
        .into()
}
