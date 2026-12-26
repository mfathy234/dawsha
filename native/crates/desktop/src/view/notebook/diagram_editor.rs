//! The diagram editor dialog: the simple rows or the text on the left, the drawing on the right.

use crate::app::notebook::diagrams::{DiagramMsg, Draft, EditorMenu, CODE, ROWS};
use crate::app::notebook::{self, NotebookMsg};
use crate::app::{notebook_links as links, App, Msg};
use crate::diagram_draw::Format;
use crate::diagram_edit;
use crate::notebook::Link;
use crate::ui::tokens::{SP1, SP2, SP3, SP5, SP6};
use crate::ui::{self, diagram_kit, icons, IconSize, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDE: f32 = 1240.0;
const HIGH: f32 = 780.0;
const LEFT: f32 = 400.0;
const HEAD: f32 = 40.0;
const FOOT: f32 = 44.0;
const MESSAGE: f32 = 56.0;
const AROUND: f32 = 56.0;

fn send(message: DiagramMsg) -> Msg {
    Msg::Notebook(NotebookMsg::Diagram(message))
}

/// How large the drawing is shown: what was chosen, else as large as fits.
fn zoom(draft: &Draft, room: (f32, f32)) -> f32 {
    let Some(picture) = &draft.picture else {
        return 1.0;
    };
    draft.zoom.unwrap_or_else(|| {
        let wide = (room.0 - AROUND) / picture.width;
        let high = (room.1 - AROUND) / picture.height;
        wide.min(high).clamp(0.6, 1.25)
    })
}

fn close_button<'a>(look: &Look) -> Element<'a, Msg> {
    ui::icon_btn(
        look,
        icons::CLOSE,
        "Cancel",
        IconSize::Sm,
        false,
        Some(send(DiagramMsg::Cancel)),
    )
}

fn head<'a>(look: &Look, draft: &Draft, shown: f32) -> Element<'a, Msg> {
    let rows = draft.shown_rows().is_some();
    let allowed = draft.rows.is_ok() && draft.fault.is_none();
    let simple = allowed.then(|| send(DiagramMsg::Simple(true)));
    let tabs = ui::segmented(
        look,
        ui::SegStyle::Soft,
        true,
        vec![
            ui::segment_maybe("Simple", rows, simple),
            ui::segment("Text", !rows, send(DiagramMsg::Simple(false))),
        ],
    );
    let step = |icon, tip, by: f32| {
        let press = send(DiagramMsg::Zoom(Some(shown * by)));
        ui::icon_btn(look, icon, tip, IconSize::Sm, false, Some(press))
    };
    let percent = ui::t(
        look,
        Role::Secondary,
        format!("{}%", (shown * 100.0).round()),
    );
    row![
        ui::t(
            look,
            Role::DialogTitle,
            diagram_edit::title(&draft.source())
        ),
        tabs,
        Space::new().width(Length::Fill),
        step(icons::MINUS, "Smaller", 0.8),
        container(percent).center_x(44.0),
        step(icons::PLUS, "Larger", 1.25),
        ui::btn(look, Kind::Ghost, "Fit")
            .size(Size::Sm)
            .on_press(send(DiagramMsg::Zoom(None))),
        close_button(look),
    ]
    .spacing(SP2)
    .height(HEAD)
    .align_y(Vertical::Center)
    .into()
}

/// Whether this kind of diagram has a simple editor at all.
fn has_simple(draft: &Draft) -> bool {
    let title = diagram_edit::title(&draft.source());
    matches!(title, "Sequence diagram" | "Flow diagram")
}

/// What is said under the text: the wrong line, or why the simple editor is off.
fn message<'a>(look: &Look, draft: &Draft) -> Element<'a, Msg> {
    let words = |ink, text: String| ui::tc(look, Role::Secondary, ink, text);
    let held: Element<'a, Msg> = match (&draft.fault, &draft.rows) {
        (Some(fault), _) => {
            let line = fault
                .line
                .map_or_else(String::new, |line| format!("Line {line}: "));
            let kept = match draft.picture {
                Some(_) => "The drawing shows the last text that worked. ",
                None => "",
            };
            column![
                words(Ink::Danger, format!("{line}{}", fault.reason)),
                words(
                    Ink::Text3,
                    format!("{kept}Your text is kept as you wrote it.")
                ),
            ]
            .into()
        }
        (None, Err(why)) if draft.simple || has_simple(draft) => words(
            Ink::Text3,
            format!(
                "The simple editor cannot show {} (line {}), so this diagram is edited as text. \
                 Nothing was changed.",
                why.reason, why.line
            ),
        )
        .into(),
        _ => words(
            Ink::Text3,
            "Change the text and the drawing follows.".into(),
        )
        .into(),
    };
    container(held).height(MESSAGE).clip(true).into()
}

fn left<'a>(look: &Look, draft: &'a Draft, width: f32, height: f32) -> Element<'a, Msg> {
    if let Some(rows) = draft.shown_rows() {
        let body = super::diagram_fields::pane(look, rows, draft.menu);
        return container(ui::scroll_named(look, ROWS, body))
            .width(width)
            .height(height)
            .into();
    }
    let code = diagram_kit::Code {
        content: &draft.text,
        bad: draft.fault.as_ref().and_then(|fault| fault.line),
        id: CODE,
        width,
        height: height - MESSAGE - SP2,
        escape: send(DiagramMsg::Cancel),
    };
    column![
        diagram_kit::code(look, code, |action| send(DiagramMsg::Text(action))),
        message(look, draft)
    ]
    .spacing(SP2)
    .width(width)
    .into()
}

/// The session the note is linked to, when it is open.
fn target(app: &App, draft: &Draft) -> Option<(usize, String)> {
    let item = notebook::find(app, draft.note()?)?;
    let session = |link: &crate::notebook::Linked| matches!(link.to, Link::Session { .. });
    if !item.links.iter().any(session) {
        return None;
    }
    (0..app.panes.len())
        .filter(|at| app.panes[*at].kind.agent().is_some() && !app.panes[*at].ended())
        .find(|at| links::links_pane(app, item, *at))
        .map(|at| (at, app.panes[at].name.clone()))
}

fn save_button<'a>(look: &Look, draft: &Draft) -> Element<'a, Msg> {
    let open = draft.menu == Some(EditorMenu::Save);
    let toggle = send(DiagramMsg::Menu((!open).then_some(EditorMenu::Save)));
    let anchor = ui::btn(look, Kind::Ghost, "Save")
        .size(Size::Sm)
        .trailing(icons::CHEVRON_DOWN)
        .on_press_maybe(draft.picture.as_ref().map(|_| toggle));
    let menu = open.then(|| {
        let row = |words: &str, format| {
            ui::note_menu_row(look, None, words.into(), "", send(DiagramMsg::Save(format)))
        };
        ui::dropdown_panel(
            look,
            200.0,
            vec![
                row("SVG, sharp at any size", Format::Svg),
                row("PNG picture", Format::Png),
            ],
        )
    });
    ui::dropdown(anchor, menu, send(DiagramMsg::Menu(None)))
}

fn foot<'a>(app: &App, look: &Look, draft: &Draft) -> Element<'a, Msg> {
    let ghost = |words: String, press: Option<Msg>| {
        ui::btn(look, Kind::Ghost, words)
            .size(Size::Sm)
            .on_press_maybe(press)
    };
    let copy = draft.picture.as_ref().map(|_| send(DiagramMsg::Copy));
    let mut line = row![ghost("Copy picture".into(), copy), save_button(look, draft),]
        .spacing(SP2)
        .height(FOOT)
        .align_y(Vertical::Center);
    if let Some((index, name)) = target(app, draft) {
        let words = format!("Send to {}", ui::fit_text(&name, 28));
        line = line.push(ghost(words, Some(send(DiagramMsg::SendTo(index)))));
    }
    let said = draft.said.clone().unwrap_or_default();
    let done = if draft.at.is_none() {
        "Add to note"
    } else {
        "Done"
    };
    line.push(
        container(ui::tc(look, Role::Secondary, Ink::Text3, said))
            .width(Length::Fill)
            .padding([0.0, SP1]),
    )
    .push(ghost("Cancel".into(), Some(send(DiagramMsg::Cancel))))
    .push(
        ui::btn(look, Kind::Primary, done)
            .size(Size::Sm)
            .on_press(send(DiagramMsg::Done)),
    )
    .into()
}

pub(super) fn dialog<'a>(app: &'a App, look: Look, draft: &'a Draft) -> Element<'a, Msg> {
    iced::widget::responsive(move |window| {
        let wide = (window.width - SP6 * 2.0).min(WIDE);
        let high = (window.height - SP6 * 2.0).min(HIGH);
        let left_wide = LEFT.min((wide * 0.42).floor());
        let body_high = high - SP6 * 2.0 - HEAD - FOOT - SP3 * 2.0;
        let room = (wide - SP6 * 2.0 - left_wide - SP5, body_high);
        let shown = zoom(draft, room);
        let drawing = draft.picture.as_ref().map(|picture| {
            let size = (picture.width * shown, picture.height * shown);
            (picture.handle.clone(), size.0, size.1)
        });
        let stage = diagram_kit::stage(&look, drawing, draft.fault.is_some(), room);
        let body = column![
            head(&look, draft, shown),
            row![left(&look, draft, left_wide, body_high), stage].spacing(SP5),
            foot(app, &look, draft)
        ]
        .spacing(SP3);
        ui::modal(
            &look,
            Space::new(),
            ui::dialog_card(&look, wide, body),
            send(DiagramMsg::Cancel),
        )
    })
    .into()
}
