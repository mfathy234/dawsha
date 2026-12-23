//! A diagram with its zoom bar, its stage, and what it says when it cannot be drawn.

use crate::app::files::preview::{stage_id, Diagram, DiagramKind, Drawn, PreviewMsg};
use crate::app::sessions::SessionsMsg;
use crate::app::Msg;
use crate::files_ui::FilesMsg;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, mouse_area, row, Space};
use iced::{Alignment, Element, Length, Size};

const PAD: f32 = 24.0;
const JDK_URL: &str = "https://learn.microsoft.com/java/openjdk/download";

fn say(message: PreviewMsg) -> Msg {
    Msg::Files(FilesMsg::Preview(message))
}

/// One diagram filling the room given. An embedded one can show its source instead.
pub(super) fn view(
    look: &Look,
    diagram: &Diagram,
    index: usize,
    embedded: bool,
) -> Element<'static, Msg> {
    let body: Element<'static, Msg> = match &diagram.drawn {
        Drawn::Drawing => container(ui::loading(look, "Drawing the diagram…"))
            .padding(ui::tokens::SP4)
            .height(Length::Fill)
            .into(),
        Drawn::Picture {
            handle,
            width,
            height,
            ..
        } => {
            let source = embedded && diagram.source_shown;
            let stage = if source {
                source_of(look, &diagram.source)
            } else {
                stage(
                    look,
                    diagram,
                    index,
                    handle.clone(),
                    Size::new(*width, *height),
                )
            };
            column![bar(look, diagram, index, embedded), stage].into()
        }
        Drawn::NoJava => setup(
            look,
            diagram,
            "Install Java to see this diagram".to_string(),
            Some(
                ui::btn(look, Kind::Ghost, "Get Microsoft OpenJDK")
                    .on_press(Msg::Sessions(SessionsMsg::OpenLink(JDK_URL.to_string())))
                    .into(),
            ),
        ),
        Drawn::NoJar { custom: true, .. } => setup(
            look,
            diagram,
            "PlantUML jar was not found. Check its path in Settings.".to_string(),
            None,
        ),
        Drawn::NoJar { why, .. } => {
            let words = why.clone().unwrap_or_else(|| {
                format!(
                    "Dawsha downloads PlantUML (MIT, about {} MB) once to draw diagrams on this computer.",
                    crate::plantuml::JAR_BYTES.div_ceil(1_000_000)
                )
            });
            let download = ui::btn(look, Kind::Default, "Download");
            let download = if diagram.downloading {
                ui::btn(look, Kind::Default, "Downloading…")
            } else {
                download.on_press(say(PreviewMsg::AskDownload(true)))
            };
            setup(look, diagram, words, Some(download.into()))
        }
        Drawn::Failed { error, line } => {
            let mut actions = row![].spacing(ui::tokens::SP2);
            if let Some(line) = line {
                let line = diagram.line + line.saturating_sub(1);
                actions = actions.push(
                    ui::btn(look, Kind::Default, format!("Line {line}"))
                        .on_press(say(PreviewMsg::ErrorLine(line))),
                );
            }
            actions = actions.push(
                ui::btn(look, Kind::Default, "Retry").on_press(say(PreviewMsg::Retry(index))),
            );
            setup(look, diagram, error.clone(), Some(actions.into()))
        }
    };
    let mut all = column![body].height(Length::Fill);
    if let Some(notice) = &diagram.notice {
        all = all.push(
            container(ui::tc(look, Role::Caption, Ink::Text2, notice.clone()))
                .padding([ui::tokens::SP2, ui::tokens::SP3]),
        );
    }
    ui::region(look.p.surface, all)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn bar(look: &Look, diagram: &Diagram, index: usize, embedded: bool) -> Element<'static, Msg> {
    let label = match diagram.kind {
        DiagramKind::PlantUml => "PlantUML",
        DiagramKind::Mermaid => "Mermaid",
    };
    let small = |label: &'static str, message: PreviewMsg| {
        ui::btn(look, Kind::Ghost, label).on_press(say(message))
    };
    let mut bar = row![
        container(ui::tc(look, Role::Caption, Ink::Text2, label)).width(Length::Fill),
        small("−", PreviewMsg::Zoom(index, 0.8)),
        container(ui::tc(
            look,
            Role::Caption,
            Ink::Text2,
            format!("{}%", (diagram.zoom * 100.0).round())
        ))
        .center_x(Length::Fixed(42.0)),
        small("+", PreviewMsg::Zoom(index, 1.25)),
        small("Fit", PreviewMsg::Fit(index)),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Alignment::Center);
    if embedded {
        let toggle = if diagram.source_shown {
            "Diagram"
        } else {
            "Source"
        };
        bar = bar.push(small(toggle, PreviewMsg::SourceToggle(index)));
    }
    ui::region(
        look.p.chrome,
        bar.padding([ui::tokens::SP2, ui::tokens::SP3]),
    )
    .width(Length::Fill)
    .into()
}

fn stage(
    look: &Look,
    diagram: &Diagram,
    index: usize,
    handle: iced::widget::svg::Handle,
    natural: Size,
) -> Element<'static, Msg> {
    let look = *look;
    let zoom = diagram.zoom;
    let paper = diagram.kind == DiagramKind::PlantUml;
    iced::widget::responsive(move |room: Size| {
        let fit = (room.width - PAD * 2.0).max(80.0);
        let width = natural.width.min(fit) * zoom;
        let height = width * natural.height / natural.width;
        let picture = iced::widget::svg(handle.clone())
            .width(Length::Fixed(width))
            .height(Length::Fixed(height));
        let picture = ui::layout::paper(picture, paper);
        let canvas = container(picture)
            .width(Length::Fixed(room.width.max(width + PAD * 2.0)))
            .align_x(Alignment::Center)
            .padding(PAD);
        let mut area = mouse_area(canvas)
            .on_press(say(PreviewMsg::Press(index)))
            .on_release(say(PreviewMsg::Release))
            .on_exit(say(PreviewMsg::Release))
            .on_move(move |_| say(PreviewMsg::Drag))
            .on_scroll(move |delta| say(PreviewMsg::Wheel(index, delta)));
        if zoom > 1.0 {
            area = area.interaction(iced::mouse::Interaction::Grab);
        }
        ui::layout::stage_scroll(&look, stage_id(index), area)
    })
    .into()
}

fn source_of(look: &Look, source: &str) -> Element<'static, Msg> {
    let words = ui::t(look, Role::Mono, source.to_string());
    ui::scroll(
        look,
        container(words)
            .width(Length::Fill)
            .padding(ui::tokens::SP4),
    )
}

/// Why there is no drawing, what can be done, and the source.
fn setup(
    look: &Look,
    diagram: &Diagram,
    words: String,
    action: Option<Element<'static, Msg>>,
) -> Element<'static, Msg> {
    let mut note = column![ui::tc(look, Role::Secondary, Ink::Text2, words)]
        .spacing(ui::tokens::SP3)
        .padding(ui::tokens::SP4);
    if let Some(action) = action {
        note = note.push(action);
    }
    column![
        note.width(Length::Fill),
        source_of(look, &diagram.source),
        Space::new()
    ]
    .into()
}
