//! "Add a diagram": the kinds to start from.

use crate::app::notebook::diagrams::{DiagramMsg, Goal};
use crate::app::notebook::{self, NotebookMsg};
use crate::app::{App, Msg};
use crate::diagram_draw::Colors;
use crate::diagram_edit::Start;
use crate::ui::tokens::{SP1, SP3, SP4};
use crate::ui::{self, diagram_kit, icons, IconSize, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 960.0;
/// The window kept free beside the dialog.
const AROUND: f32 = 80.0;
const PREVIEW: f32 = 190.0;
const AS_TEXT: &str =
    "stateDiagram-v2\n  [*] --> New\n  New --> Paid\n  Paid --> Ready\n  Ready --> [*]";

fn send(message: DiagramMsg) -> Msg {
    Msg::Notebook(NotebookMsg::Diagram(message))
}

fn preview(app: &App, look: &Look, start: Start) -> Element<'static, Msg> {
    if start == Start::Drawing {
        return super::drawing_card::sample(look, PREVIEW);
    }
    let Some(source) = start.tile() else {
        return ui::t(look, Role::MonoSm, AS_TEXT).into();
    };
    let colors = Colors::now(&app.settings);
    match app.notebook.diagrams.art.get(colors, source) {
        Some(Ok(drawn)) => {
            diagram_kit::picture(drawn.handle.clone(), (drawn.width, drawn.height), PREVIEW)
        }
        _ => Space::new().into(),
    }
}

/// Where the diagram will go, in words.
fn line(app: &App, goal: &Goal) -> String {
    let kept = crate::system_words::on(
        "Made on this PC, kept with the note.",
        "Made on this Mac, kept with the note.",
    );
    match goal {
        Goal::Into(id) => {
            let title = notebook::find(app, id).map_or("", |item| item.text.as_str());
            let title = ui::fit_text(title, 60);
            format!("It goes at the end of “{title}”. {kept}")
        }
        Goal::Fresh => {
            let project = notebook::draft_project(app);
            let name = super::project_name(app, project.as_deref());
            format!("It starts a new note in {name}. {kept}")
        }
    }
}

pub(super) fn dialog(app: &App, look: &Look, goal: &Goal) -> Element<'static, Msg> {
    let close = send(DiagramMsg::CloseChooser);
    let cross = ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        Some(close.clone()),
    );
    let head = row![
        ui::t(look, Role::DialogTitle, "Add a diagram"),
        Space::new().width(Length::Fill),
        cross,
    ]
    .align_y(Vertical::Center);
    let tiles = Start::ALL.iter().fold(row![].spacing(SP3), |tiles, start| {
        tiles.push(diagram_kit::tile(
            look,
            preview(app, look, *start),
            start.name(),
            start.line(),
            send(DiagramMsg::Start(*start)),
        ))
    });
    let what = ui::tc(look, Role::Secondary, Ink::Text2, line(app, goal));
    let body = column![column![head, what].spacing(SP1), tiles].spacing(SP4);
    ui::modal(
        look,
        Space::new(),
        ui::dialog_card(look, WIDTH.min(app.window.width - AROUND), body),
        close,
    )
}
